use super::{BridgeStats, MidiSink};

/// Track overlapping Note Ons without allocating or allowing unbounded cleanup.
const MAX_VOICES: u8 = 128;

struct Channel {
    keys: [u8; 128],
    voices: u8,
    sustain: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            keys: [0; 128],
            voices: 0,
            sustain: false,
        }
    }
}

#[derive(Default)]
pub(super) struct ActiveNotes([Channel; 16]);

impl ActiveNotes {
    /// Only observe complete messages the output has accepted.
    pub(super) fn observe(&mut self, bytes: &[u8]) {
        if bytes == [0xFF] {
            *self = Self::default();
            return;
        }
        let &[status, key, value] = bytes else {
            return;
        };
        let channel = &mut self.0[usize::from(status & 0x0F)];
        match (status & 0xF0, key, value) {
            (0x80, _, _) | (0x90, _, 0) => {
                let count = &mut channel.keys[usize::from(key)];
                if *count > 0 && channel.voices <= MAX_VOICES {
                    *count -= 1;
                    channel.voices -= 1;
                }
            }
            (0x90, _, _) if channel.voices <= MAX_VOICES => {
                // One past the limit latches the channel-wide fallback until panic.
                channel.voices += 1;
                channel.keys[usize::from(key)] += 1;
            }
            (0xB0, 64, _) => channel.sustain = value >= 64,
            (0xB0, 121, _) => channel.sustain = false,
            (0xB0, 120 | 123..=127, _) => {
                channel.keys.fill(0);
                channel.voices = 0;
            }
            _ => {}
        }
    }

    pub(super) fn finish(
        self,
        midi: &mut impl MidiSink,
        stats: &mut BridgeStats,
        result: anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        match self.release(midi, stats) {
            Ok(()) => result,
            Err(cleanup) => match result {
                Err(original) if super::terminal_midi_error(&original) => Err(original),
                Err(original) => {
                    Err(cleanup.context(format!("MIDI cleanup failed after {original:#}")))
                }
                Ok(()) => Err(cleanup.context("MIDI cleanup failed")),
            },
        }
    }

    /// Best effort on the original sink only. A failed send must never queue
    /// cleanup for a replacement device or mask the original disconnect.
    fn release(self, midi: &mut impl MidiSink, stats: &mut BridgeStats) -> anyhow::Result<()> {
        let mut send = |bytes: [u8; 3]| {
            if let Err(error) = midi.send(&bytes) {
                stats.output_errors = stats.output_errors.saturating_add(1);
                if super::terminal_midi_error(&error) {
                    return Err(error);
                }
            }
            Ok(())
        };
        for (channel, state) in (0_u8..16).zip(self.0) {
            if state.voices > MAX_VOICES {
                send([0xB0 | channel, 123, 0])?;
            } else if state.voices > 0 {
                for (key, count) in (0_u8..128).zip(state.keys) {
                    for _ in 0..count {
                        send([0x80 | channel, key, 0])?;
                    }
                }
            }
            if state.sustain {
                send([0xB0 | channel, 64, 0])?;
            }
        }
        Ok(())
    }
}
