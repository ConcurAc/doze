use std::path::Path;

use doze_clap::{Clap, host::ClapNode};
use doze_host::{HostApi, HostError, HostState};
use doze_graph::Node;

// The plugin backend keeps a process-global factory, so artifact tests must
// not init the same library concurrently.
static ARTIFACT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn missing_path_errors() {
    let err = Clap::load(Path::new("/nonexistent/x.clap"));
    assert!(matches!(err, Err(HostError::Load(_))));
}

#[test]
fn load_native_lib_is_unsupported() {
    // Any shared object without `clap_entry`; libc is always mapped.
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    let libc = maps
        .lines()
        .filter_map(|l| l.split_whitespace().last())
        .find(|p| p.ends_with("/libc.so.6"))
        .expect("libc mapped");
    let err = Clap::load(Path::new(libc));
    assert!(matches!(err, Err(HostError::Unsupported)));
}

#[test]
fn loads_plugin_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert_eq!(inst.channels(), 2);
}

#[test]
fn channel_mismatch_errors() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let err = Clap::instantiate::<f32>(&lib, 48_000.0, 4, 512).err().expect("instantiate should fail");
    assert!(matches!(err, HostError::Channels { expected: 4, got: 2 }));
}

#[test]
fn zero_frames_errors() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let err = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 0).err().expect("instantiate should fail");
    assert!(matches!(err, HostError::Load(_)));
}

#[test]
fn processes_artifact_when_present() {
    use doze_graph::{Block, BlockMut, Node};
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let mut node = ClapNode::new(inst);

    let input = [0.5f32; 1024];
    let mut output = [0.0f32; 1024];
    let ib = Block::new(&input, 2, 512).unwrap();
    let ob = BlockMut::new(&mut output, 2, 512).unwrap();
    node.process(ib, ob);

    assert!(output.iter().all(|s| s.is_finite()));
}

#[test]
fn param_change_reaches_audio_when_artifact_present() {
    use doze_graph::{Block, BlockMut};
    use doze_host::HostParams;
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let params = Clap::params(&inst).expect("params");
    let info = params.info(0).expect("one param");
    assert!(params.set(info.id, 0.0), "param set is queued");
    let mut node = ClapNode::new(inst);

    let input = [0.5f32; 1024];
    let mut output = [1.0f32; 1024];
    let ib = Block::new(&input, 2, 512).unwrap();
    let ob = BlockMut::new(&mut output, 2, 512).unwrap();
    node.process(ib, ob);

    assert!(
        output.iter().all(|s| s.abs() < 0.05),
        "queued param set applied to audio: {:?}",
        &output[..4]
    );
}

#[test]
fn one_library_many_instances() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let a = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let b = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert_eq!(a.channels(), 2);
    assert_eq!(b.channels(), 2);
}

#[test]
fn gui_extension_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    assert!(Clap::gui(&inst).is_some());
}

#[test]
fn state_round_trip_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let Some(state) = Clap::state(&inst) else {
        return;
    };
    let saved = state.save().expect("save");
    assert!(state.load(&saved));
}

#[test]
fn describes_plugins_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let descriptors = Clap::descriptors(&lib);
    assert!(!descriptors.is_empty());
    assert!(!descriptors[0].id.is_empty());
    assert!(!descriptors[0].name.is_empty());
}

#[test]
fn latency_is_queryable_when_artifact_present() {
    let Ok(path) = std::env::var("DOZE_TEST_CLAP") else {
        return;
    };
    let _guard = ARTIFACT_LOCK.lock().unwrap();
    let lib = Clap::load(Path::new(&path)).unwrap();
    let inst = Clap::instantiate::<f32>(&lib, 48_000.0, 2, 512).unwrap();
    let node = Clap::node::<f32>(inst);
    let latency = node.latency();
    assert!(latency < 48_000 * 60, "implausible latency {latency}");
}
