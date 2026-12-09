use std::path::Path;

use doze_host::{HostApi, HostError, HostState};
use doze_vst3::{
    Vst3,
    host::Vst3Node,
};

// Artifact tests load a real .vst3 module; skip without the env var.
static ARTIFACT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn missing_path_errors() {
    let err = Vst3::load(Path::new("/nonexistent/x.so"));
    assert!(matches!(err, Err(HostError::Load(_))));
}

#[test]
fn load_native_lib_is_unsupported() {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    let libc = maps
        .lines()
        .filter_map(|l| l.split_whitespace().last())
        .find(|p| p.ends_with("/libc.so.6"))
        .expect("libc mapped");
    let err = Vst3::load(Path::new(libc));
    assert!(matches!(err, Err(HostError::Unsupported)));
}

#[test]
fn loads_plugin_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert_eq!(inst.channels(), 2);
}

#[test]
fn processes_artifact_when_present() {
    use doze_graph::{Block, BlockMut, Node};
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let mut node = Vst3Node::new(inst);

    let input = [0.5f32; 1024];
    let mut output = [0.0f32; 1024];
    let ib = Block::new(&input, 2, 512).unwrap();
    let ob = BlockMut::new(&mut output, 2, 512).unwrap();
    node.process(ib, ob);

    assert!(output.iter().all(|s| s.is_finite()));
}

#[test]
fn processes_artifact_f64_when_present() {
    use doze_graph::{Block, BlockMut, Node};
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f64>(&lib, 48_000.0, 2, 512).unwrap();
    let mut node = Vst3Node::<f64>::new(inst);

    let input = [0.5f64; 1024];
    let mut output = [0.0f64; 1024];
    let ib = Block::new(&input, 2, 512).unwrap();
    let ob = BlockMut::new(&mut output, 2, 512).unwrap();
    node.process(ib, ob);

    assert!(output.iter().all(|s| s.is_finite()));
}

#[test]
fn param_change_reaches_audio_when_artifact_present() {
    use doze_graph::{Block, BlockMut, Node};
    use doze_host::HostParams;
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let params = Vst3::params(&inst).expect("params");
    let info = params.info(0).expect("one param");
    assert!(params.set(info.id, 0.0), "param set applies");
    let mut node = Vst3Node::new(inst);

    let input = [0.5f32; 1024];
    let mut output = [1.0f32; 1024];
    let ib = Block::new(&input, 2, 512).unwrap();
    let ob = BlockMut::new(&mut output, 2, 512).unwrap();
    node.process(ib, ob);

    assert!(
        output.iter().all(|s| s.abs() < 0.05),
        "param change reached audio: {:?}",
        &output[..4]
    );
}

#[test]
fn one_library_many_instances() {
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let a = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let b = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert_eq!(a.channels(), 2);
    assert_eq!(b.channels(), 2);
}

#[test]
fn gui_extension_when_artifact_present() {
    use doze_host::{HostGui, WindowApi};
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let gui = Vst3::gui(&inst).expect("plugin exposes a GUI");
    assert!(gui.create(WindowApi::X11, false));
    assert!(gui.get_size().is_some());
}

#[test]
fn state_round_trip_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let inst = Vst3::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let state = Vst3::state(&inst).expect("state");
    let saved = state.save().expect("save");
    assert!(!saved.is_empty());
    assert!(state.load(&saved));
}

#[test]
fn describes_plugins_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_VST3") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Vst3::load(Path::new(&path)).unwrap();
    let descriptors = Vst3::descriptors(&lib);
    assert!(!descriptors.is_empty());
    assert!(!descriptors[0].id.is_empty());
    assert!(!descriptors[0].name.is_empty());
}
