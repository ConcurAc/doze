use doze_graph::{Block, BlockMut, Node};
use doze_host::prelude::*;
use doze_host::{ParamFlags, PluginDescriptor, WindowApi, WindowHandle};
use std::path::Path;

struct Fake;
struct FakeLib;
struct FakeInst {
    channels: usize,
}
struct FakeGui;

struct FakeParams {
    value: std::cell::Cell<f64>,
}

struct FakeState {
    data: std::cell::RefCell<Vec<u8>>,
}

impl HostState for FakeState {
    fn save(&self) -> Option<Vec<u8>> {
        Some(self.data.borrow().clone())
    }
    fn load(&self, data: &[u8]) -> bool {
        *self.data.borrow_mut() = data.to_vec();
        true
    }
}

impl HostParams for FakeParams {
    fn count(&self) -> usize {
        1
    }
    fn info(&self, index: usize) -> Option<ParamInfo> {
        (index == 0).then(|| ParamInfo {
            id: 7,
            name: "gain".into(),
            min: 0.0,
            max: 2.0,
            default: 1.0,
            step_count: None,
            flags: ParamFlags {
                automatable: true,
                ..Default::default()
            },
        })
    }
    fn get(&self, id: ParamId) -> Option<f64> {
        (id == 7).then(|| self.value.get())
    }
    fn set(&self, id: ParamId, normalized: f64) -> bool {
        if id != 7 {
            return false;
        }
        self.value.set(normalized.clamp(0.0, 1.0));
        true
    }
    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String> {
        (id == 7).then(|| format!("{normalized:.2}"))
    }
}

struct FakeNode {
    channels: usize,
}

/// Compile-check: host seam admits a backend whose node processes `f32`.
#[allow(dead_code)]
fn f32_node_is_a_valid_choice<A: HostApi + doze_host::HostApiF32>()
where
    A::Node<f32>: doze_graph::Node<f32>,
{
}

/// Compile-check: the host seam admits a backend whose node processes `f64`.
#[allow(dead_code)]
fn f64_node_is_a_valid_choice<A: HostApi + doze_host::HostApiF64>()
where
    A::Node<f64>: doze_graph::Node<f64>,
{
}

impl doze_graph::Node<f32> for FakeNode {
    fn process(&mut self, input: Block<'_, f32>, output: BlockMut<'_, f32>) {
        assert_eq!(self.channels, output.channels());
        let _ = input;
    }
    fn latency(&self) -> usize {
        0
    }
}

impl HostGui for FakeGui {
    fn create(&self, _api: WindowApi, _floating: bool) -> bool {
        true
    }
    fn destroy(&self) {}
    fn set_parent(&self, _parent: Option<WindowHandle>) {}
    fn show(&self) -> bool {
        true
    }
    fn hide(&self) -> bool {
        true
    }
    fn set_size(&self, _w: u32, _h: u32) -> bool {
        true
    }
    fn get_size(&self) -> Option<(u32, u32)> {
        Some((200, 100))
    }
}

impl HostApi for Fake {
    const SUFFIX: &'static str = "fake";
    type Library = FakeLib;
    type Instance = FakeInst;
    type Gui = FakeGui;
    type Params = FakeParams;
    type State = FakeState;
    type Node<S: doze_common::sample::SampleFormatOf> = FakeNode;
    fn load(_p: &Path) -> Result<Self::Library, HostError> {
        Ok(FakeLib)
    }
    fn instantiate<S: doze_common::sample::SampleFormatOf>(
        _l: &Self::Library,
        _sr: f64,
        channels: usize,
        _frames: usize,
    ) -> Result<Self::Instance, HostError> {
        Ok(FakeInst { channels })
    }
    fn instantiate_class<S: doze_common::sample::SampleFormatOf>(
        _l: &Self::Library,
        _sr: f64,
        channels: usize,
        _frames: usize,
        _class: usize,
    ) -> Result<Self::Instance, HostError> {
        Ok(FakeInst { channels })
    }
    fn set_gui_host(_l: &Self::Library, _host: std::sync::Arc<dyn GuiHost>) {}
    fn set_host_callbacks(_l: &Self::Library, _callbacks: std::sync::Arc<dyn HostCallbacks>) {}
    fn descriptors(_l: &Self::Library) -> Vec<PluginDescriptor> {
        vec![PluginDescriptor {
            id: "fake.plugin".into(),
            name: "Fake".into(),
            vendor: "doze".into(),
            version: "1.0".into(),
            category: Some("effect".into()),
        }]
    }
    fn gui(_i: &Self::Instance) -> Option<Self::Gui> {
        Some(FakeGui)
    }
    fn params(_i: &Self::Instance) -> Option<Self::Params> {
        Some(FakeParams {
            value: std::cell::Cell::new(0.5),
        })
    }
    fn state(_i: &Self::Instance) -> Option<Self::State> {
        Some(FakeState {
            data: std::cell::RefCell::new(vec![1, 2, 3]),
        })
    }
    fn node<S: doze_common::sample::SampleFormatOf>(i: Self::Instance) -> Self::Node<S> {
        FakeNode {
            channels: i.channels,
        }
    }
}

impl doze_host::HostApiF32 for Fake {}

#[test]
fn host_api_wires_library_instance_node() {
    let lib = Fake::load(Path::new("x")).unwrap();
    let inst = Fake::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert!(Fake::gui(&inst).is_some());
    let node = Fake::node::<f32>(inst);
    assert_eq!(node.latency(), 0);
}

#[test]
fn host_error_has_unsupported() {
    let e = HostError::Unsupported;
    assert!(matches!(e, HostError::Unsupported));
}

#[test]
fn host_gui_defaults_are_permissive() {
    let gui = FakeGui;
    assert!(gui.get_preferred_api().is_none());
    assert!(!gui.can_resize());
    assert!(gui.get_resize_hints().is_none());
    let mut size = (10, 10);
    assert!(gui.adjust_size(&mut size));
}

#[test]
fn scan_finds_matching_entries_recursively() {
    let root = std::env::temp_dir().join(format!("doze-scan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("nested")).unwrap();
    std::fs::write(root.join("a.fake"), b"").unwrap();
    std::fs::write(root.join("nested/b.fake"), b"").unwrap();
    std::fs::write(root.join("ignored.txt"), b"").unwrap();

    let found = discovery::scan::<Fake>(&root);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|(_, d)| d.name == "Fake"));
    assert!(found.iter().any(|(p, _)| p.ends_with("a.fake")));
    assert!(found.iter().any(|(p, _)| p.ends_with("nested/b.fake")));

    std::fs::remove_dir_all(&root).unwrap();
    assert!(discovery::scan::<Fake>(&root).is_empty());
}

#[test]
fn host_state_round_trips() {
    let lib = Fake::load(Path::new("x")).unwrap();
    let inst = Fake::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let state = Fake::state(&inst).unwrap();
    assert_eq!(state.save().as_deref(), Some(&[1, 2, 3][..]));
    assert!(state.load(&[9, 8]));
    assert_eq!(state.save().as_deref(), Some(&[9, 8][..]));
}

#[test]
fn host_params_get_set_and_normalize() {
    let lib = Fake::load(Path::new("x")).unwrap();
    let inst = Fake::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let params = Fake::params(&inst).unwrap();
    assert_eq!(params.count(), 1);
    let info = params.info(0).unwrap();
    assert_eq!(info.id, 7);
    assert_eq!(info.normalize(1.0), 0.5);
    assert_eq!(info.denormalize(0.75), 1.5);
    assert_eq!(params.get(7), Some(0.5));
    assert!(params.set(7, 0.25));
    assert_eq!(params.get(7), Some(0.25));
    assert!(!params.set(99, 0.5));
    assert_eq!(params.value_to_text(7, 0.25).as_deref(), Some("0.25"));
}
