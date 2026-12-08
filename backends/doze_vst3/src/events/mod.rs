//! Host event iteration and plugin event dispatch for the VST3 process path.

pub mod midi;
pub mod param;
pub mod transport;

use std::marker::PhantomData;

use doze_common::identifier::IdentifierHash;
use doze_plugin::events::{
    Event, EventSender, HostEvent, PluginEvent, PluginParamEvent,
};
use vst3::Steinberg::{
    kResultOk,
    Vst::{
        IComponentHandler, IEventList, IParameterChanges, ProcessContext,
    },
};

use crate::plugin::Vst3Resources;

/// Chains transport, parameter changes and MIDI into one host-event iterator.
pub struct Vst3HostEvents<'a> {
    transport: Option<Event<HostEvent>>,
    params: param::Vst3ParamChanges<'a>,
    midi: midi::Vst3Events,
}

impl<'a> Vst3HostEvents<'a> {
    /// Build the chained iterator for one process call.
    pub fn new(
        parameter_changes: *mut IParameterChanges,
        events: *mut IEventList,
        resources: &'a Vst3Resources,
        context: Option<&ProcessContext>,
    ) -> Self {
        Self {
            transport: transport::process_context_to_transport(context),
            params: param::Vst3ParamChanges::new(parameter_changes, resources),
            midi: midi::Vst3Events::new(events),
        }
    }
}

impl Iterator for Vst3HostEvents<'_> {
    type Item = Event<HostEvent>;

    fn next(&mut self) -> Option<Self::Item> {
        self.transport
            .take()
            .or_else(|| self.params.next())
            .or_else(|| self.midi.next())
    }
}

/// Routes plugin events back to the host's output lists.
pub struct Vst3EventSender<'a, 'p> {
    output_events: *mut IEventList,
    output_params: *mut IParameterChanges,
    resources: &'a Vst3Resources,
    data: &'a midi::Vst3MidiData,
    handler: *mut IComponentHandler,
    _plugin: PhantomData<&'p ()>,
}

impl<'a, 'p> Vst3EventSender<'a, 'p> {
    /// Build the sender for one process call's output lists.
    pub fn new(
        output_events: *mut IEventList,
        output_params: *mut IParameterChanges,
        resources: &'a Vst3Resources,
        data: &'a midi::Vst3MidiData,
        handler: *mut IComponentHandler,
    ) -> Self {
        Self {
            output_events,
            output_params,
            resources,
            data,
            handler,
            _plugin: PhantomData,
        }
    }

    fn add_param(&self, id: u32, sample_offset: u32, value: f64) -> bool {
        if self.output_params.is_null() {
            return false;
        }
        let mut index = 0;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let queue = unsafe {
            ((*(*self.output_params).vtbl).addParameterData)(
                self.output_params,
                &id,
                &mut index,
            )
        };
        if queue.is_null() {
            return false;
        }
        let mut point = 0;
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        unsafe {
            ((*(*queue).vtbl).addPoint)(queue, sample_offset as i32, value, &mut point)
                == kResultOk
        }
    }

    fn gesture(&self, id: u32, begin: bool) -> bool {
        if self.handler.is_null() {
            return false;
        }
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let result = unsafe {
            if begin {
                ((*(*self.handler).vtbl).beginEdit)(self.handler, id)
            } else {
                ((*(*self.handler).vtbl).endEdit)(self.handler, id)
            }
        };
        result == kResultOk
    }
}

impl<'h, 'p> EventSender for Vst3EventSender<'h, 'p> {
    type Event = Event<PluginEvent<'p>>;

    fn send(&mut self, event: Self::Event) -> bool {
        let Event {
            sample_offset,
            event,
            ..
        } = event;
        match event {
            PluginEvent::Param(PluginParamEvent::Value { id, value, .. }) => {
                let id = IdentifierHash::<u32>::from(id).get();
                let Some(normalized) = self.resources.normalized(id, value) else {
                    return false;
                };
                self.add_param(id, sample_offset, normalized)
            }
            PluginEvent::Param(PluginParamEvent::GestureBegin { id }) => {
                self.gesture(IdentifierHash::<u32>::from(id).get(), true)
            }
            PluginEvent::Param(PluginParamEvent::GestureEnd { id }) => {
                self.gesture(IdentifierHash::<u32>::from(id).get(), false)
            }
            PluginEvent::Midi(midi) => {
                midi::send_plugin_midi(self.output_events, &midi, sample_offset, self.data)
            }
        }
    }
}
