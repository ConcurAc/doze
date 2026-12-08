//! VST3 plugin factory: class discovery and instance creation.

use std::ffi::c_void;

use doze_plugin::{
    factory::plugin::{PluginDefinition, PluginFactoryBuilder},
    plugin::{PluginDescriptor, PluginFeature},
};
use vst3::Steinberg::{
    FIDString, FUnknown, IPluginFactory2, IPluginFactory2Trait,
    IPluginFactoryTrait, PClassInfo, PClassInfo2, PClassInfo_, PFactoryInfo, PFactoryInfo_, TUID,
    int32, kInvalidArgument, kOutOfMemory, kResultOk, tresult,
};
use vst3::{Class, ComWrapper};

use crate::{
    Vst3,
    plugin::{Vst3Component, Vst3Controller, copy_cstring, fuid},
};

/// One plugin's component/controller pair and the definition they are built from.
pub struct Vst3FactoryEntry {
    /// Component class id derived from the plugin descriptor.
    pub component_cid: TUID,
    /// Controller class id derived from the plugin descriptor.
    pub controller_cid: TUID,
    /// The definition used to build component and controller instances.
    pub definition: PluginDefinition<Vst3>,
}

impl Vst3FactoryEntry {
    fn new(definition: PluginDefinition<Vst3>) -> Self {
        Self {
            component_cid: fuid(&definition.descriptor.id, b"component"),
            controller_cid: fuid(&definition.descriptor.id, b"controller"),
            definition,
        }
    }
}

/// VST3 plugin factory backed by the doze plugin definitions.
pub struct Vst3Factory {
    entries: Vec<Vst3FactoryEntry>,
}

impl From<PluginFactoryBuilder<Vst3>> for Vst3Factory {
    fn from(builder: PluginFactoryBuilder<Vst3>) -> Self {
        Self {
            entries: builder.into_iter().map(Vst3FactoryEntry::new).collect(),
        }
    }
}

impl Class for Vst3Factory {
    type Interfaces = (IPluginFactory2,);
}

impl IPluginFactoryTrait for Vst3Factory {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };
        let descriptor = self.entries.first().map(|entry| &entry.definition.descriptor);

        copy_cstring(
            descriptor.map_or("", |d| d.vendor.as_ref().to_str().unwrap_or("")),
            &mut info.vendor,
        );
        copy_cstring(
            descriptor
                .and_then(|d| d.url.as_ref())
                .and_then(|url| url.as_ref().to_str().ok())
                .unwrap_or(""),
            &mut info.url,
        );
        copy_cstring("", &mut info.email);
        info.flags = PFactoryInfo_::FactoryFlags_::kUnicode as int32;
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn countClasses(&self) -> int32 {
        (self.entries.len() * 2) as int32
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getClassInfo(&self, index: int32, info: *mut PClassInfo) -> tresult {
        let index = index as usize;
        let Some(entry) = self.entries.get(index / 2) else {
            return kInvalidArgument;
        };
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };

        let (cid, category) = if index % 2 == 0 {
            (entry.component_cid, "Audio Module Class")
        } else {
            (entry.controller_cid, "Component Controller Class")
        };

        info.cid = cid;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        copy_cstring(category, &mut info.category);
        copy_cstring(
            entry.definition.descriptor.name.as_ref().to_str().unwrap_or(""),
            &mut info.name,
        );
        kResultOk
    }

    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        obj: *mut *mut c_void,
    ) -> tresult {
        if cid.is_null() || iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: pointer validity follows the VST3 contract at this call site.
        let cid = unsafe { &*(cid as *const TUID) };

        for entry in &self.entries {
            let instance = if *cid == entry.component_cid {
                ComWrapper::new(Vst3Component::new(&entry.definition)).to_com_ptr::<FUnknown>()
            } else if *cid == entry.controller_cid {
                ComWrapper::new(Vst3Controller::new(&entry.definition)).to_com_ptr::<FUnknown>()
            } else {
                continue;
            };
            let Some(instance) = instance else {
                return kOutOfMemory;
            };

            let pointer = instance.as_ptr();
            // SAFETY: the vtbl callbacks are valid for the non-null COM pointer.
            return unsafe { ((*(*pointer).vtbl).queryInterface)(pointer, iid as *mut TUID, obj) };
        }

        kInvalidArgument
    }
}

impl IPluginFactory2Trait for Vst3Factory {
    /// # Safety
    /// Follows the VST3 COM contract for this callback.
    unsafe fn getClassInfo2(&self, index: int32, info: *mut PClassInfo2) -> tresult {
        let index = index as usize;
        let Some(entry) = self.entries.get(index / 2) else {
            return kInvalidArgument;
        };
        // SAFETY: the pointer is null-checked and valid when non-null per the COM contract.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };

        let descriptor = &entry.definition.descriptor;
        let (cid, category, sub_categories) = if index % 2 == 0 {
            (
                entry.component_cid,
                "Audio Module Class",
                sub_categories(descriptor),
            )
        } else {
            (entry.controller_cid, "Component Controller Class", String::new())
        };

        info.cid = cid;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        copy_cstring(category, &mut info.category);
        copy_cstring(
            descriptor.name.as_ref().to_str().unwrap_or(""),
            &mut info.name,
        );
        copy_cstring(&sub_categories, &mut info.subCategories);
        copy_cstring(
            descriptor.vendor.as_ref().to_str().unwrap_or(""),
            &mut info.vendor,
        );
        copy_cstring(
            descriptor.version.as_ref().to_str().unwrap_or(""),
            &mut info.version,
        );
        copy_cstring("", &mut info.sdkVersion);
        info.classFlags = 0;
        kResultOk
    }
}

/// VST3 sub-categories, pipe-separated, derived from the plugin's features.
fn sub_categories(descriptor: &PluginDescriptor) -> String {
    let mut parts = Vec::new();
    if descriptor.features.contains(&PluginFeature::Instrument) {
        parts.push("Instrument");
    }
    if descriptor.features.contains(&PluginFeature::Synthesizer) {
        parts.push("Synth");
    }
    if descriptor.features.contains(&PluginFeature::Sampler) {
        parts.push("Sampler");
    }
    if descriptor.features.contains(&PluginFeature::Drum) {
        parts.push("Drum");
    }
    if descriptor.features.contains(&PluginFeature::DrumMachine) {
        parts.push("DrumMachine");
    }
    if parts.is_empty() {
        "Fx".to_string()
    } else {
        parts.join("|")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use doze_common::identifier::StrongIdentifier;
    use doze_plugin::{
        extensions::params::{Param, ParamFlags, ParamGroup, ParamRange, Params},
        factory::plugin::PluginBuilder,
        plugin::{Plugin, PluginDescriptor},
        process::{Process, Status},
    };
    use vst3::{Interface, com_scrape_types::Unknown};

    struct Dummy {
        params: Vec<Param>,
    }

    impl Plugin for Dummy {
        fn activate(&mut self, _: f64, _: u32, _: u32) -> bool {
            true
        }
        fn start_processing(&mut self) -> bool {
            true
        }
        fn process(&mut self, _: Process) -> Status {
            Status::Continue
        }
        fn set_param(&mut self, index: usize, value: f64) -> bool {
            match self.params.get_mut(index) {
                Some(param) => {
                    param.value.set(value);
                    true
                }
                None => false,
            }
        }
    }

    fn param() -> Param {
        Param {
            symbol: "gain".into(),
            name: "Gain".into(),
            group: ParamGroup::default(),
            flags: ParamFlags::AUTOMATABLE,
            value: ParamRange::Continuous {
                min: 0.0,
                max: 10.0,
                default: 1.0,
            }
            .into(),
            value_to_text: |_, _| true,
            text_to_value: |_| None,
        }
    }

    fn factory() -> Vst3Factory {
        let definition: PluginDefinition<Vst3> = PluginBuilder::<Vst3, Dummy>::default()
            .set_creator(|| Box::new(Dummy { params: vec![param()] }))
            .set_descriptor(PluginDescriptor {
                id: "com.example.test".into(),
                name: "Test".into(),
                vendor: "Example".into(),
                version: "0.1.0".into(),
                url: None,
                manual_url: None,
                support_url: None,
                description: None,
                features: Vec::new(),
            })
            .add_extension(Params::<Dummy> {
                count: |plugin| plugin.params.len(),
                get: |plugin, index| plugin.params.get(index),
                flush: |_, _, _| {},
            })
            .into();

        PluginFactoryBuilder::new().add_plugin(definition).into()
    }

    fn string(field: &[vst3::Steinberg::char8]) -> String {
        field
            .iter()
            .take_while(|&&byte| byte != 0)
            .map(|&byte| byte as u8 as char)
            .collect()
    }

    #[test]
    fn factory_exposes_component_and_controller() {
        let factory = factory();
        assert_eq!(
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            unsafe { <Vst3Factory as IPluginFactoryTrait>::countClasses(&factory) },
            2
        );

        let mut class_info: PClassInfo = unsafe { std::mem::zeroed() };
        assert_eq!(
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            unsafe {
                <Vst3Factory as IPluginFactoryTrait>::getClassInfo(&factory, 0, &mut class_info)
            },
            kResultOk
        );
        assert_eq!(string(&class_info.category), "Audio Module Class");
        assert_eq!(string(&class_info.name), "Test");

        let controller_id = fuid(&StrongIdentifier::from("com.example.test"), b"controller");
        let mut obj = std::ptr::null_mut();
        assert_eq!(
            // SAFETY: pointer validity follows the VST3 contract at this call site.
            unsafe {
                <Vst3Factory as IPluginFactoryTrait>::createInstance(
                    &factory,
                    controller_id.as_ptr() as FIDString,
                    FUnknown::IID.as_ptr() as FIDString,
                    &mut obj,
                )
            },
            kResultOk
        );
        assert!(!obj.is_null());

        // SAFETY: the object pointer came from a successful createInstance.
        unsafe { Unknown::release(obj as *mut FUnknown) };
    }

    #[test]
    fn get_class_info2_reports_sub_categories() {
        let factory = factory();

        // SAFETY: the struct is plain-old-data; zeroed is a valid initial value.
        let mut info: PClassInfo2 = unsafe { std::mem::zeroed() };
        assert_eq!(
            unsafe { <Vst3Factory as IPluginFactory2Trait>::getClassInfo2(&factory, 0, &mut info) },
            kResultOk
        );
        assert_eq!(string(&info.category), "Audio Module Class");
        // Dummy has no features → default effect category.
        assert_eq!(string(&info.subCategories), "Fx");
    }

    #[test]
    fn sub_categories_map_instrument_features() {
        let descriptor = PluginDescriptor {
            id: "com.example.synth".into(),
            name: "Synth".into(),
            vendor: "Example".into(),
            version: "0.1.0".into(),
            url: None,
            manual_url: None,
            support_url: None,
            description: None,
            features: vec![PluginFeature::Instrument, PluginFeature::Synthesizer],
        };
        assert_eq!(sub_categories(&descriptor), "Instrument|Synth");
    }
}
