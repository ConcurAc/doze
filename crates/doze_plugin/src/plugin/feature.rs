/// A capability or category tag describing a plugin, used by hosts to filter
/// and group plugins (mirrors the common CLAP/VST3 feature tags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginFeature {
    /// Plugin is an instrument.
    Instrument,
    /// Plugin is an audio effect.
    AudioEffect,
    /// Plugin detects notes from audio input.
    NoteDetector,
    /// Plugin is a note/MIDI effect.
    NoteEffect,
    /// Plugin analyzes audio without changing it.
    Analyzer,
    /// Instrument that synthesizes sound.
    Synthesizer,
    /// Instrument that plays back samples.
    Sampler,
    /// Percussion/drum instrument.
    Drum,
    /// Drum machine instrument.
    DrumMachine,
    /// Filter effect.
    Filter,
    /// Phaser effect.
    Phaser,
    /// Equalizer effect.
    Equalizer,
    /// De-esser effect.
    Deesser,
    /// Phase vocoder effect.
    PhaseVocoder,
    /// Granular effect.
    Granular,
    /// Frequency shifter.
    FrequencyShifter,
    /// Pitch shifter.
    PitchShifter,
    /// Distortion effect.
    Distortion,
    /// Transient shaper.
    TransientShaper,
    /// Compressor.
    Compressor,
    /// Expander.
    Expander,
    /// Gate.
    Gate,
    /// Limiter.
    Limiter,
    /// Flanger.
    Flanger,
    /// Chorus.
    Chorus,
    /// Delay.
    Delay,
    /// Reverb.
    Reverb,
    /// Tremolo.
    Tremolo,
    /// Glitch effect.
    Glitch,
    /// Utility (gain, routing, etc.).
    Utility,
    /// Pitch correction.
    PitchCorrection,
    /// Audio restoration.
    Restoration,
    /// Multi-effect bundle.
    MultiEffects,
    /// Mixing tool.
    Mixing,
    /// Mastering tool.
    Mastering,
    /// Mono output.
    Mono,
    /// Stereo output.
    Stereo,
    /// Surround output.
    Surround,
    /// Ambisonic output.
    Ambisonic,
}
