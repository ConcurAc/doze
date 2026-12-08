use std::{ffi::{CStr, c_char}, marker::PhantomData};

use clap_sys::{
    ext::gui::{
        CLAP_EXT_GUI, CLAP_WINDOW_API_COCOA, CLAP_WINDOW_API_WAYLAND, CLAP_WINDOW_API_WIN32,
        CLAP_WINDOW_API_X11, clap_gui_resize_hints, clap_plugin_gui, clap_window,
    },
    plugin::clap_plugin,
};

use doze_common::identifier::WeakIdentifier;
use doze_plugin::{
    extensions::{IntoPayload, PluginAccess, gui::Gui},
    gui::{WindowApi, WindowHandle},
    plugin::Plugin,
};

use crate::{
    extensions::{ClapBridge, ClapExtensionDescriptor, ClapExtensions},
    plugin::ClapPluginWrapper,
};

impl<P: Plugin> IntoPayload<ClapBridge> for Gui<P> {
    fn payload() -> ClapExtensions {
        ClapGui::<P>::CLAP_EXTENSION
    }
}

struct ClapGui<P: Plugin>(PhantomData<P>);

impl<P: Plugin> ClapGui<P> {
    const CLAP_EXTENSION: ClapExtensions = &[ClapExtensionDescriptor {
        id: WeakIdentifier::from_cstr(CLAP_EXT_GUI),
        vtable: &clap_plugin_gui {
            is_api_supported: Some(Self::is_api_supported),
            get_preferred_api: Some(Self::get_preferred_api),
            create: Some(Self::create),
            destroy: Some(Self::destroy),
            set_scale: Some(Self::set_scale),
            get_size: Some(Self::get_size),
            can_resize: Some(Self::can_resize),
            get_resize_hints: Some(Self::get_resize_hints),
            adjust_size: Some(Self::adjust_size),
            set_size: Some(Self::set_size),
            set_parent: Some(Self::set_parent),
            set_transient: None,
            suggest_title: None,
            show: Some(Self::show),
            hide: Some(Self::hide),
        } as *const _ as *const _,
    }];
}

fn api_from_cstr(api: &CStr) -> Option<WindowApi> {
    if api == CLAP_WINDOW_API_X11 {
        Some(WindowApi::X11)
    } else if api == CLAP_WINDOW_API_WAYLAND {
        Some(WindowApi::Wayland)
    } else if api == CLAP_WINDOW_API_WIN32 {
        Some(WindowApi::Win32)
    } else if api == CLAP_WINDOW_API_COCOA {
        Some(WindowApi::Cocoa)
    } else {
        None
    }
}

fn api_as_cstr(api: WindowApi) -> &'static CStr {
    match api {
        WindowApi::X11 => CLAP_WINDOW_API_X11,
        WindowApi::Wayland => CLAP_WINDOW_API_WAYLAND,
        WindowApi::Win32 => CLAP_WINDOW_API_WIN32,
        WindowApi::Cocoa => CLAP_WINDOW_API_COCOA,
    }
}

impl<P: Plugin> ClapGui<P> {
    /// `clap_plugin_gui.is_api_supported` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `api` must be null or a valid NUL-terminated C string.
    unsafe extern "C" fn is_api_supported(
        clap_plugin: *const clap_plugin,
        api: *const c_char,
        is_floating: bool,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        if api.is_null() {
            return false;
        }
        // SAFETY: `api` is non-null and a valid NUL-terminated string.
        let Some(api) = api_from_cstr(unsafe { CStr::from_ptr(api) }) else {
            return false;
        };
        (gui.is_api_supported)(Gui::<P>::get(wrapper.plugin.as_ref()), api, is_floating)
    }

    /// `clap_plugin_gui.get_preferred_api` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `api` and `is_floating` must be null or valid, writable out-params.
    unsafe extern "C" fn get_preferred_api(
        clap_plugin: *const clap_plugin,
        api: *mut *const c_char,
        is_floating: *mut bool,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        let Some((preferred, floating)) =
            (gui.get_preferred_api)(Gui::<P>::get(wrapper.plugin.as_ref()))
        else {
            return false;
        };
        if !api.is_null() {
            // SAFETY: `api` is non-null and writable per the caller contract;
            // the returned string is `'static`.
            unsafe { *api = api_as_cstr(preferred).as_ptr() };
        }
        if !is_floating.is_null() {
            // SAFETY: `is_floating` is non-null and writable.
            unsafe { *is_floating = floating };
        }
        true
    }

    /// `clap_plugin_gui.create` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `api` must be null or a valid NUL-terminated C string.
    unsafe extern "C" fn create(
        clap_plugin: *const clap_plugin,
        api: *const c_char,
        is_floating: bool,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        if api.is_null() {
            return false;
        }
        // SAFETY: `api` is non-null and a valid NUL-terminated string.
        let Some(api) = api_from_cstr(unsafe { CStr::from_ptr(api) }) else {
            return false;
        };
        (gui.create)(Gui::<P>::get_mut(wrapper.plugin.as_mut()), api, is_floating)
    }

    /// `clap_plugin_gui.destroy` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn destroy(clap_plugin: *const clap_plugin) {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return;
        };
        (gui.destroy)(Gui::<P>::get_mut(wrapper.plugin.as_mut()));
    }

    /// `clap_plugin_gui.set_scale` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn set_scale(clap_plugin: *const clap_plugin, scale: f64) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        (gui.set_scale)(Gui::<P>::get_mut(wrapper.plugin.as_mut()), scale)
    }

    /// `clap_plugin_gui.get_size` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `width` and `height` must be null or valid, writable out-params.
    unsafe extern "C" fn get_size(
        clap_plugin: *const clap_plugin,
        width: *mut u32,
        height: *mut u32,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        let Some(size) = (gui.get_size)(Gui::<P>::get(wrapper.plugin.as_ref())) else {
            return false;
        };
        if !width.is_null() {
            // SAFETY: `width` is non-null and writable.
            unsafe { *width = size.0 };
        }
        if !height.is_null() {
            // SAFETY: `height` is non-null and writable.
            unsafe { *height = size.1 };
        }
        true
    }

    /// `clap_plugin_gui.can_resize` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn can_resize(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        (gui.can_resize)(Gui::<P>::get(wrapper.plugin.as_ref()))
    }

    /// `clap_plugin_gui.get_resize_hints` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `hints` must be null or a valid, writable out-param.
    unsafe extern "C" fn get_resize_hints(
        clap_plugin: *const clap_plugin,
        hints: *mut clap_gui_resize_hints,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        let Some(h) = (gui.get_resize_hints)(Gui::<P>::get(wrapper.plugin.as_ref())) else {
            return false;
        };
        if !hints.is_null() {
            // SAFETY: `hints` is non-null and writable per the caller contract.
            unsafe {
                *hints = clap_gui_resize_hints {
                    can_resize_horizontally: h.can_resize_horizontally,
                    can_resize_vertically: h.can_resize_vertically,
                    preserve_aspect_ratio: h.preserve_aspect_ratio,
                    aspect_ratio_width: h.aspect_ratio_width,
                    aspect_ratio_height: h.aspect_ratio_height,
                }
            };
        }
        true
    }

    /// `clap_plugin_gui.adjust_size` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `width` and `height` must be valid, writable out-params.
    unsafe extern "C" fn adjust_size(
        clap_plugin: *const clap_plugin,
        width: *mut u32,
        height: *mut u32,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        if width.is_null() || height.is_null() {
            return false;
        }
        // SAFETY: `width` and `height` are non-null and readable per the caller
        // contract.
        let mut size = unsafe { (*width, *height) };
        if !(gui.adjust_size)(Gui::<P>::get_mut(wrapper.plugin.as_mut()), &mut size) {
            return false;
        }
        // SAFETY: `width` and `height` are writable per the caller contract.
        unsafe {
            *width = size.0;
            *height = size.1;
        }
        true
    }

    /// `clap_plugin_gui.set_size` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn set_size(
        clap_plugin: *const clap_plugin,
        width: u32,
        height: u32,
    ) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        (gui.set_size)(Gui::<P>::get_mut(wrapper.plugin.as_mut()), width, height)
    }

    /// `clap_plugin_gui.set_parent` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate;
    /// `window` must be null or a valid `clap_window`.
    unsafe extern "C" fn set_parent(clap_plugin: *const clap_plugin, window: *const clap_window) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        // SAFETY: `window` is null or valid per the caller contract.
        let parent = unsafe { window.as_ref() }.and_then(|w| {
            // SAFETY: `w.api` is a valid NUL-terminated string per the CLAP
            // window contract.
            let api = api_from_cstr(unsafe { CStr::from_ptr(w.api) })?;
            Some(WindowHandle {
                api,
                // SAFETY: reading the raw handle from the valid `clap_window`.
                handle: unsafe { w.specific.ptr } as usize,
            })
        });
        (gui.set_parent)(Gui::<P>::get_mut(wrapper.plugin.as_mut()), parent);
        true
    }

    /// `clap_plugin_gui.show` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn show(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        (gui.show)(Gui::<P>::get_mut(wrapper.plugin.as_mut()))
    }

    /// `clap_plugin_gui.hide` callback.
    ///
    /// # Safety
    /// `clap_plugin` must be a valid, live `clap_plugin` created by this crate.
    unsafe extern "C" fn hide(clap_plugin: *const clap_plugin) -> bool {
        // SAFETY: `clap_plugin` is valid per the caller contract; `from_raw_mut`
        // handles null.
        let Some(wrapper) = (unsafe { ClapPluginWrapper::from_raw_mut(clap_plugin) }) else {
            return false;
        };
        let Some(gui) = wrapper.extensions.get::<Gui<P>>() else {
            return false;
        };
        (gui.hide)(Gui::<P>::get_mut(wrapper.plugin.as_mut()))
    }
}
