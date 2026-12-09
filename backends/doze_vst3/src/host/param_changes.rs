//! Host-side `IParameterChanges`/`IParamValueQueue` implementations.
//!
//! VST3 delivers parameter automation to the component through
//! `ProcessData::inputParameterChanges` and receives it back through
//! `outputParameterChanges` — both are host-supplied `IParameterChanges`
//! objects. This module builds one of each, preallocated per parameter so the
//! audio thread neither allocates nor locks.
//!
//! This is the COM trust boundary, so `unsafe` is allowed here.

#![allow(unsafe_code)]

use std::{
    ptr::null_mut,
    sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering},
};

use vst3::Steinberg::Vst::{
    IParamValueQueue, IParamValueQueueTrait, IParameterChanges, IParameterChangesTrait, ParamID,
    ParamValue,
};
use vst3::Steinberg::{int32, kResultFalse, kResultOk, tresult};
use vst3::{Class, ComWrapper};

/// Sentinel for an unused queue slot.
const INVALID_ID: ParamID = ParamID::MAX;

/// One parameter's sample-accurate value points, backed by fixed arrays so
/// filling it never allocates.
struct ParamQueue {
    id: AtomicU32,
    count: AtomicI32,
    offsets: Box<[AtomicI32]>,
    values: Box<[AtomicU64]>,
}

impl ParamQueue {
    fn new(capacity: usize) -> Self {
        Self {
            id: AtomicU32::new(INVALID_ID),
            count: AtomicI32::new(0),
            offsets: (0..capacity)
                .map(|_| AtomicI32::new(0))
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            values: (0..capacity)
                .map(|_| AtomicU64::new(0))
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        }
    }

    fn reset(&self) {
        self.id.store(INVALID_ID, Ordering::Relaxed);
        self.count.store(0, Ordering::Relaxed);
    }
}

impl Class for ParamQueue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for ParamQueue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id.load(Ordering::Relaxed)
    }

    unsafe fn getPointCount(&self) -> int32 {
        self.count.load(Ordering::Relaxed)
    }

    unsafe fn getPoint(
        &self,
        index: int32,
        sample_offset: *mut int32,
        value: *mut ParamValue,
    ) -> tresult {
        let count = self.count.load(Ordering::Relaxed);
        if index < 0 || index >= count {
            return kResultFalse;
        }
        // SAFETY: the plugin passes writable out-params per the COM contract.
        unsafe {
            if !sample_offset.is_null() {
                *sample_offset = self.offsets[index as usize].load(Ordering::Relaxed);
            }
            if !value.is_null() {
                *value = f64::from_bits(self.values[index as usize].load(Ordering::Relaxed));
            }
        }
        kResultOk
    }

    unsafe fn addPoint(
        &self,
        sample_offset: int32,
        value: ParamValue,
        index: *mut int32,
    ) -> tresult {
        let count = self.count.load(Ordering::Relaxed);
        if count as usize >= self.offsets.len() {
            return kResultFalse;
        }
        self.offsets[count as usize].store(sample_offset, Ordering::Relaxed);
        self.values[count as usize].store(value.to_bits(), Ordering::Relaxed);
        // SAFETY: the plugin passes a writable out-param per the COM contract.
        unsafe {
            if !index.is_null() {
                *index = count;
            }
        }
        self.count.store(count + 1, Ordering::Relaxed);
        kResultOk
    }
}

/// A preallocated `IParameterChanges` with one [`ParamQueue`] slot per plugin
/// parameter.
pub(crate) struct HostParamChanges {
    active: AtomicI32,
    // Owned so the queue COM objects stay alive for the process call.
    queues: Vec<ComWrapper<ParamQueue>>,
    queue_ptrs: Vec<*mut IParamValueQueue>,
}

impl HostParamChanges {
    /// `param_count` queue slots, each holding up to `points_per_queue` points.
    pub(crate) fn new(param_count: usize, points_per_queue: usize) -> Self {
        let capacity = param_count.max(1);
        let mut queues = Vec::with_capacity(capacity);
        let mut queue_ptrs = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            let wrapper = ComWrapper::new(ParamQueue::new(points_per_queue.max(1)));
            let ptr = wrapper
                .as_com_ref::<IParamValueQueue>()
                .expect("IParamValueQueue is in the class interface list")
                .as_ptr();
            queues.push(wrapper);
            queue_ptrs.push(ptr);
        }
        Self {
            active: AtomicI32::new(0),
            queues,
            queue_ptrs,
        }
    }

    /// Clear every slot before a process block.
    pub(crate) fn reset(&self) {
        self.active.store(0, Ordering::Relaxed);
        for queue in &self.queues {
            queue.reset();
        }
    }

    /// Add one (sample-offset 0) point for `id`, merging into an existing slot
    /// so a parameter set twice before a block applies once. Returns `false`
    /// when every slot is taken.
    pub(crate) fn push_input(&self, id: ParamID, value: ParamValue) -> bool {
        for queue in &self.queues {
            if queue.id.load(Ordering::Relaxed) == id {
                queue.count.store(0, Ordering::Relaxed);
                queue.offsets[0].store(0, Ordering::Relaxed);
                queue.values[0].store(value.to_bits(), Ordering::Relaxed);
                queue.count.store(1, Ordering::Relaxed);
                return true;
            }
        }
        let active = self.active.load(Ordering::Relaxed) as usize;
        if active >= self.queues.len() {
            return false;
        }
        let queue = &self.queues[active];
        queue.id.store(id, Ordering::Relaxed);
        queue.count.store(0, Ordering::Relaxed);
        queue.offsets[0].store(0, Ordering::Relaxed);
        queue.values[0].store(value.to_bits(), Ordering::Relaxed);
        queue.count.store(1, Ordering::Relaxed);
        self.active.store((active + 1) as i32, Ordering::Relaxed);
        true
    }

    /// Visit every (id, value) point the plugin wrote into `outputParameterChanges`.
    pub(crate) fn each_output(&self, mut f: impl FnMut(ParamID, ParamValue)) {
        let active = self.active.load(Ordering::Relaxed) as usize;
        for queue in self.queues.iter().take(active) {
            let id = queue.id.load(Ordering::Relaxed);
            let count = queue.count.load(Ordering::Relaxed);
            for point in 0..count.max(0) as usize {
                f(id, f64::from_bits(queue.values[point].load(Ordering::Relaxed)));
            }
        }
    }
}

impl Class for HostParamChanges {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for HostParamChanges {
    unsafe fn getParameterCount(&self) -> int32 {
        self.active.load(Ordering::Relaxed)
    }

    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= self.queue_ptrs.len() {
            return null_mut();
        }
        self.queue_ptrs[index as usize]
    }

    unsafe fn addParameterData(
        &self,
        id: *const ParamID,
        index: *mut int32,
    ) -> *mut IParamValueQueue {
        // SAFETY: the plugin passes a non-null id per the COM contract.
        if id.is_null() {
            return null_mut();
        }
        let id = unsafe { *id };
        for (slot, queue) in self.queues.iter().enumerate() {
            if queue.id.load(Ordering::Relaxed) == id {
                // SAFETY: the plugin passes a writable out-param per the COM contract.
                unsafe {
                    if !index.is_null() {
                        *index = slot as int32;
                    }
                }
                return self.queue_ptrs[slot];
            }
        }
        let active = self.active.load(Ordering::Relaxed) as usize;
        if active >= self.queues.len() {
            return null_mut();
        }
        let queue = &self.queues[active];
        queue.id.store(id, Ordering::Relaxed);
        queue.count.store(0, Ordering::Relaxed);
        // SAFETY: the plugin passes a writable out-param per the COM contract.
        unsafe {
            if !index.is_null() {
                *index = active as int32;
            }
        }
        self.active.store((active + 1) as i32, Ordering::Relaxed);
        self.queue_ptrs[active]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_merges_repeated_param_and_round_trips() {
        let changes = HostParamChanges::new(2, 1);
        assert!(changes.push_input(7, 0.5));
        assert!(changes.push_input(7, 0.25)); // merge, last wins
        assert!(changes.push_input(9, 0.75));
        assert!(!changes.push_input(11, 0.0)); // no slot left

        assert_eq!(unsafe { changes.getParameterCount() }, 2);

        // SAFETY: the returned pointer is a live queue object for the call.
        let q0 = unsafe { vst3::ComRef::from_raw(changes.getParameterData(0)) }.unwrap();
        assert_eq!(unsafe { q0.getParameterId() }, 7);
        assert_eq!(unsafe { q0.getPointCount() }, 1);
        let (mut offset, mut value) = (0, 0.0);
        assert_eq!(unsafe { q0.getPoint(0, &mut offset, &mut value) }, kResultOk);
        assert_eq!((offset, value), (0, 0.25));
    }

    #[test]
    fn output_add_and_read_back() {
        let changes = HostParamChanges::new(2, 4);
        let mut index = -1;
        // SAFETY: the returned pointer is a live queue object for the call.
        let queue =
            unsafe { vst3::ComRef::from_raw(changes.addParameterData(&3, &mut index)) }.unwrap();
        assert_eq!(index, 0);
        assert_eq!(unsafe { queue.addPoint(0, 0.1, null_mut()) }, kResultOk);
        assert_eq!(unsafe { queue.addPoint(4, 0.2, null_mut()) }, kResultOk);

        let mut seen = Vec::new();
        changes.each_output(|id, value| seen.push((id, value)));
        assert_eq!(seen, vec![(3, 0.1), (3, 0.2)]);
    }
}
