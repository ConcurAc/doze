//! VST3 `ProcessContext` -> host transport event.

use doze_plugin::events::{
    BeatsTimeline, Event, EventFlags, HostEvent, Tempo, TimeSignature, TransportEvent,
    TransportFlags,
};
use vst3::Steinberg::Vst::{ProcessContext, ProcessContext_};

/// Convert a VST3 process context into a host transport event, if present.
pub fn process_context_to_transport(
    context: Option<&ProcessContext>,
) -> Option<Event<HostEvent>> {
    let context = context?;
    let state = context.state;

    let mut flags = TransportFlags::empty();
    if state & ProcessContext_::StatesAndFlags_::kPlaying != 0 {
        flags |= TransportFlags::PLAYING;
    }
    if state & ProcessContext_::StatesAndFlags_::kRecording != 0 {
        flags |= TransportFlags::RECORDING;
    }
    if state & ProcessContext_::StatesAndFlags_::kCycleActive != 0 {
        flags |= TransportFlags::LOOP_ACTIVE;
    }

    let cycle = (state & ProcessContext_::StatesAndFlags_::kCycleValid != 0).then_some((
        context.cycleStartMusic,
        context.cycleEndMusic,
    ));

    let transport = TransportEvent {
        sample_offset: 0,
        flags,
        bpm: (state & ProcessContext_::StatesAndFlags_::kTempoValid != 0).then_some(Tempo {
            bpm: context.tempo,
            bpm_increment: 0.0,
        }),
        beats: (state & ProcessContext_::StatesAndFlags_::kProjectTimeMusicValid != 0).then_some(
            BeatsTimeline {
                song_position: context.projectTimeMusic,
                bar_start: if state & ProcessContext_::StatesAndFlags_::kBarPositionValid != 0 {
                    context.barPositionMusic
                } else {
                    0.0
                },
                // VST3 has no bar number; hosts derive it from barPositionMusic.
                bar_number: 0,
                loop_start: cycle.map_or(0.0, |c| c.0),
                loop_end: cycle.map_or(0.0, |c| c.1),
            },
        ),
        seconds: None,
        time_signature: (state & ProcessContext_::StatesAndFlags_::kTimeSigValid != 0)
            .then_some(TimeSignature {
                numerator: context.timeSigNumerator.max(0) as u16,
                denominator: context.timeSigDenominator.max(0) as u16,
            }),
    };

    Some(Event {
        sample_offset: 0,
        flags: EventFlags::empty(),
        event: HostEvent::Transport(transport),
    })
}
