//! Format-agnostic parameter access.
//!
//! [`HostParams`] is the host-side view of a plugin's parameters: enumerated
//! metadata plus normalized (`0..=1`) get/set. Backends map their native
//! parameter model onto it, so host code never names CLAP or VST3 types.

/// Stable parameter identifier, as the plugin format defines it.
pub type ParamId = u32;

/// Capability flags, the subset every backend can report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParamFlags {
    /// The host may automate the parameter.
    pub automatable: bool,
    /// The user cannot change the parameter.
    pub readonly: bool,
    /// The parameter should not be shown in the UI.
    pub hidden: bool,
    /// Values are discrete steps rather than continuous.
    pub stepped: bool,
    /// The value wraps (for example phase or pan).
    pub periodic: bool,
    /// The parameter is the plugin's bypass switch.
    pub bypass: bool,
}

/// Metadata for one parameter.
///
/// `min`, `max`, and `default` are **plain** values; [`normalize`] and
/// [`denormalize`] convert to and from the normalized form used by
/// [`HostParams::get`] and [`HostParams::set`].
///
/// [`normalize`]: ParamInfo::normalize
/// [`denormalize`]: ParamInfo::denormalize
#[derive(Clone, Debug, PartialEq)]
pub struct ParamInfo {
    /// Stable identifier.
    pub id: ParamId,
    /// Display name.
    pub name: String,
    /// Lowest plain value.
    pub min: f64,
    /// Highest plain value.
    pub max: f64,
    /// Default plain value.
    pub default: f64,
    /// Number of steps for a stepped parameter, `None` when continuous.
    pub step_count: Option<u32>,
    /// Capability flags.
    pub flags: ParamFlags,
}

impl ParamInfo {
    /// Convert a plain value to normalized `0..=1`.
    pub fn normalize(&self, plain: f64) -> f64 {
        let span = self.max - self.min;
        if span > 0.0 {
            ((plain - self.min) / span).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Convert a normalized `0..=1` value back to plain.
    pub fn denormalize(&self, normalized: f64) -> f64 {
        self.min + normalized.clamp(0.0, 1.0) * (self.max - self.min)
    }
}

/// A plugin's parameters, as seen by the host.
///
/// Values passed to and returned from [`get`](Self::get) and [`set`](Self::set)
/// are normalized to `0..=1`; use [`ParamInfo::denormalize`] for plain values.
///
/// Backends that cannot apply a change synchronously (CLAP routes changes
/// through the audio process) queue it and return `true`; the value lands on
/// the next process block. [`set`](Self::set) is a control-thread call and may
/// allocate: never call it from the audio thread. All methods may be called
/// from one control thread; the backends' event queues are single-producer.
pub trait HostParams {
    /// Number of parameters.
    fn count(&self) -> usize;

    /// Metadata for the parameter at `index` (`0..count()`).
    fn info(&self, index: usize) -> Option<ParamInfo>;

    /// Current normalized value of `id`.
    fn get(&self, id: ParamId) -> Option<f64>;

    /// Set `id` to a normalized value. Returns whether the backend applied it.
    fn set(&self, id: ParamId, normalized: f64) -> bool;

    /// Human-readable rendering of `id` at a normalized value.
    fn value_to_text(&self, id: ParamId, normalized: f64) -> Option<String>;

    /// Start a user gesture (knob grab). Default: no-op.
    fn begin_edit(&self, _id: ParamId) {}

    /// End a user gesture. Default: no-op.
    fn end_edit(&self, _id: ParamId) {}
}
