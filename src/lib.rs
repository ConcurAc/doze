pub use doze_common as common;

#[cfg(feature = "graph")]
pub use doze_graph as graph;

#[cfg(feature = "plugin")]
pub use doze_plugin as plugin;

#[cfg(feature = "host")]
pub use doze_host as host;

#[cfg(feature = "clap")]
pub use doze_clap as clap;
#[cfg(feature = "vst3")]
pub use doze_vst3 as vst3;

pub mod prelude {
    pub use doze_common::prelude::{
        GuiResizeHints, Primitive, PrimitiveCast, Reader, ReaderExt, Sample, SampleFormat,
        SampleFormatOf, WindowApi, WindowHandle, Writer, WriterExt, io,
    };

    #[cfg(feature = "graph")]
    pub use doze_graph::prelude::{
        Block, BlockMut, CompileError, Config, Edge, EventReceiver, EventSender, InnerGraph, Node,
    };

    #[cfg(feature = "plugin")]
    pub use doze_plugin::prelude::{
        AudioBuffer, AudioPortDescriptor, AudioPortFlags, AudioPorts, AudioPortsActivation,
        EditSink, Entry, Event, EventFlags, Gui, GuiBackend, HostEvent, HostMidiEvent,
        HostParamEvent, IntoPayload, Latency, MidiNote, NoteContext, NoteDialects, NoteExpression,
        NotePortDescriptor, NotePorts, Param, ParamFlags, ParamGroup, ParamInterpolation,
        ParamRange, ParamUnit, ParamValue, Params, Path, Plugin, PluginApi, PluginBuilder,
        PluginDescriptor, PluginEvent, PluginFactoryBuilder, PluginFeature, PluginMidiEvent,
        PluginParamEvent, PortDirection, PortGroup, Process, Render, RenderMode, State,
        StateContext, StateContextType, Status, Tail,
    };

    #[cfg(feature = "host")]
    pub use doze_host::prelude::{
        GuiHost, HostApi, HostApiF32, HostApiF64, HostCallbacks, HostError, HostGui, HostOptions,
        HostParams, HostState, LogLevel, ParamEvent, ParamEventQueue, ParamId, ParamInfo, discovery,
    };

    #[cfg(feature = "clap")]
    pub use crate::clap::Clap;
    #[cfg(feature = "vst3")]
    pub use crate::vst3::Vst3;
}
