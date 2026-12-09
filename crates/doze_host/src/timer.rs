//! Host timer pump.
//!
//! Plugins expect `clap_host_timer_support` callbacks on the main thread (DPF
//! timers touch UI state), so backends register a pump here and the host calls
//! [`pump_timers`] from its main loop instead of spawning timer threads.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

type Pump = Arc<dyn Fn() + Send + Sync>;

static PUMPS: OnceLock<Mutex<HashMap<u64, Pump>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn pumps() -> &'static Mutex<HashMap<u64, Pump>> {
    PUMPS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// A registered main-thread pump; deregisters when dropped.
pub struct TimerPump {
    id: u64,
}

impl TimerPump {
    /// Run `pump` every time the host calls [`pump_timers`].
    pub fn new(pump: impl Fn() + Send + Sync + 'static) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        pumps().lock().unwrap().insert(id, Arc::new(pump));
        Self { id }
    }
}

impl Drop for TimerPump {
    fn drop(&mut self) {
        pumps().lock().unwrap().remove(&self.id);
    }
}

/// Fire every registered pump. Call from the host's main thread.
pub fn pump_timers() {
    let pumps: Vec<Pump> = pumps().lock().unwrap().values().cloned().collect();
    for pump in pumps {
        pump();
    }
}
