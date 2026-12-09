use doze_host::prelude::*;

struct Fake;
struct FakeLib;
struct FakeInst {
    channels: usize,
}
struct FakeGui;

struct FakeNode {
    channels: usize,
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
    type Library = FakeLib;
    type Instance = FakeInst;
    type Gui = FakeGui;
    type Node = FakeNode;
    fn load(_p: &Path) -> Result<Self::Library, HostError> {
        Ok(FakeLib)
    }
    fn instantiate(
        _l: &Self::Library,
        _sr: f64,
        channels: usize,
        _frames: usize,
    ) -> Result<Self::Instance, HostError> {
        Ok(FakeInst { channels })
    }
    fn gui(_i: &Self::Instance) -> Option<Self::Gui> {
        Some(FakeGui)
    }
    fn node(i: Self::Instance) -> Self::Node {
        FakeNode {
            channels: i.channels,
        }
    }
}

#[test]
fn host_api_wires_library_instance_node() {
    let lib = Fake::load(Path::new("x")).unwrap();
    let inst = Fake::instantiate(&lib, 48_000.0, 2, 512).unwrap();
    assert!(Fake::gui(&inst).is_some());
    let node = Fake::node(inst);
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
    gui.set_title("untitled");
    gui.set_transient(None);
}
