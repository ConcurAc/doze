use std::any::Any;

use doze_plugin::{
    extensions::{Extension, IntoPayload, PluginAccess, gui::Gui},
    gui::{EditSink, WindowApi, WindowHandle},
    plugin::Plugin,
};

use crate::extensions::{Vst3Bridge, Vst3Gui, Vst3Payload};

impl<P: Plugin> IntoPayload<Vst3Bridge> for Gui<P> {
    fn payload() -> Vst3Payload {
        Vst3Payload::Gui(Vst3Gui {
            create: create::<P>,
            destroy: destroy::<P>,
            set_parent: set_parent::<P>,
            show: show::<P>,
            hide: hide::<P>,
            get_size: get_size::<P>,
            set_size: set_size::<P>,
            can_resize: can_resize::<P>,
            set_edit_sink: set_edit_sink::<P>,
        })
    }
}

fn extension<P: Plugin>(ext: &dyn Extension) -> &Gui<P> {
    (ext as &dyn Any)
        .downcast_ref::<Gui<P>>()
        .expect("VST3 gui extension does not match the plugin type")
}

fn create<P: Plugin>(
    ext: &dyn Extension,
    plugin: &mut dyn Plugin,
    api: WindowApi,
    floating: bool,
) -> bool {
    let gui = extension::<P>(ext);
    (gui.create)(
        <Gui<P> as PluginAccess<P>>::get_mut(plugin),
        api,
        floating,
    )
}

fn destroy<P: Plugin>(ext: &dyn Extension, plugin: &mut dyn Plugin) {
    let gui = extension::<P>(ext);
    (gui.destroy)(<Gui<P> as PluginAccess<P>>::get_mut(plugin));
}

fn set_parent<P: Plugin>(
    ext: &dyn Extension,
    plugin: &mut dyn Plugin,
    parent: Option<WindowHandle>,
) {
    let gui = extension::<P>(ext);
    (gui.set_parent)(
        <Gui<P> as PluginAccess<P>>::get_mut(plugin),
        parent,
    );
}

fn show<P: Plugin>(ext: &dyn Extension, plugin: &mut dyn Plugin) -> bool {
    let gui = extension::<P>(ext);
    (gui.show)(<Gui<P> as PluginAccess<P>>::get_mut(plugin))
}

fn hide<P: Plugin>(ext: &dyn Extension, plugin: &mut dyn Plugin) -> bool {
    let gui = extension::<P>(ext);
    (gui.hide)(<Gui<P> as PluginAccess<P>>::get_mut(plugin))
}

fn get_size<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin) -> Option<(u32, u32)> {
    let gui = extension::<P>(ext);
    (gui.get_size)(<Gui<P> as PluginAccess<P>>::get(plugin))
}

fn set_size<P: Plugin>(
    ext: &dyn Extension,
    plugin: &mut dyn Plugin,
    width: u32,
    height: u32,
) -> bool {
    let gui = extension::<P>(ext);
    (gui.set_size)(
        <Gui<P> as PluginAccess<P>>::get_mut(plugin),
        width,
        height,
    )
}

fn can_resize<P: Plugin>(ext: &dyn Extension, plugin: &dyn Plugin) -> bool {
    let gui = extension::<P>(ext);
    (gui.can_resize)(<Gui<P> as PluginAccess<P>>::get(plugin))
}

fn set_edit_sink<P: Plugin>(ext: &dyn Extension, plugin: &mut dyn Plugin, sink: EditSink) {
    let gui = extension::<P>(ext);
    (gui.set_edit_sink)(
        <Gui<P> as PluginAccess<P>>::get_mut(plugin),
        sink,
    );
}
