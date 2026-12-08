//! Parameter-change queues: VST3 `IParameterChanges` <-> host param events.

use doze_plugin::events::{Event, EventFlags, HostEvent, HostParamEvent, NoteContext};
use vst3::Steinberg::{kResultOk, Vst::{IParamValueQueue, IParameterChanges}};

use crate::plugin::Vst3Resources;

fn context() -> NoteContext {
    NoteContext {
        note_id: None,
        port: None,
        channel: None,
        key: None,
    }
}

/// Iterator over incoming `IParameterChanges`, yielding normalized->plain events.
pub struct Vst3ParamChanges<'a> {
    changes: *mut IParameterChanges,
    resources: &'a Vst3Resources,
    queue_index: i32,
    queue_count: i32,
    queue: *mut IParamValueQueue,
    point_index: i32,
}

impl<'a> Vst3ParamChanges<'a> {
    /// Wrap a parameter-change list (or null for none).
    pub fn new(changes: *mut IParameterChanges, resources: &'a Vst3Resources) -> Self {
        let queue_count = if changes.is_null() {
            0
        } else {
            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            unsafe { ((*(*changes).vtbl).getParameterCount)(changes) }
        };
        Self {
            changes,
            resources,
            queue_index: 0,
            queue_count,
            queue: std::ptr::null_mut(),
            point_index: 0,
        }
    }
}

impl Iterator for Vst3ParamChanges<'_> {
    type Item = Event<HostEvent>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.queue.is_null() {
                if self.queue_index >= self.queue_count {
                    return None;
                }
                // SAFETY: pointer validity follows the VST3 contract at this call site.
                self.queue = unsafe {
                    ((*(*self.changes).vtbl).getParameterData)(self.changes, self.queue_index)
                };
                self.queue_index += 1;
                self.point_index = 0;
                if self.queue.is_null() {
                    continue;
                }
            }

            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            let count = unsafe { ((*(*self.queue).vtbl).getPointCount)(self.queue) };
            if self.point_index >= count {
                self.queue = std::ptr::null_mut();
                continue;
            }

            let mut sample_offset = 0;
            let mut value = 0.0;
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            let result = unsafe {
                ((*(*self.queue).vtbl).getPoint)(
                    self.queue,
                    self.point_index,
                    &mut sample_offset,
                    &mut value,
                )
            };
            self.point_index += 1;
            if result != kResultOk {
                continue;
            }

            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            let id = unsafe { ((*(*self.queue).vtbl).getParameterId)(self.queue) };
            let Some(index) = self.resources.param_index(id) else {
                continue;
            };
            let Some(value) = self.resources.plain(id, value) else {
                continue;
            };
            return Some(Event {
                sample_offset: sample_offset.max(0) as u32,
                flags: EventFlags::empty(),
                event: HostEvent::Param(HostParamEvent::Value {
                    index,
                    value,
                    context: context(),
                }),
            });
        }
    }
}
