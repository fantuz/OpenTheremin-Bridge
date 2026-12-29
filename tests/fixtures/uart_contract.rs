use super::{BridgeStats, MessageProfile, forward_serial_chunk};
use crate::parser::{MidiParser, ParserStats};

const FRESH: &[u8] = include_bytes!("fresh.uart");
const SAVED: &[u8] = include_bytes!("saved.uart");

// Firmware baselines put the status byte on every message. This lets us read
// frame boundaries directly from the capture, independently of MidiParser.
fn check_splits(input: &[u8], baseline: &[u8], expected_messages: u64, diagnostics: ParserStats) {
    let expected: Vec<_> = baseline.chunk_by(|_, next| *next < 0x80).collect();
    assert_eq!(expected.len() as u64, expected_messages);

    for split in 0..=input.len() {
        let mut parser = MidiParser::default();
        let mut stats = BridgeStats::default();
        let mut parsed = Vec::new();
        let mut sent = Vec::new();
        for chunk in [&input[..split], &input[split..]] {
            forward_serial_chunk(
                chunk,
                &mut parser,
                MessageProfile::OpenTheremin,
                &mut stats,
                |message, allowed| {
                    assert!(allowed);
                    parsed.push(message.as_bytes().to_vec());
                },
                |message| {
                    sent.push(message.as_bytes().to_vec());
                    Ok(())
                },
            )
            .unwrap();
        }
        parser.reset_stream(); // Count any unfinished message at the end, too.
        assert_eq!(parsed, expected, "decoded at split {split}");
        assert_eq!(sent, expected, "forwarded at split {split}");
        assert_eq!(
            parser.stats(),
            ParserStats {
                bytes_received: input.len() as u64,
                messages_emitted: expected_messages,
                ..diagnostics
            },
            "parser at split {split}",
        );
        assert_eq!(stats.parsed_messages, expected_messages);
        assert_eq!(stats.forwarded_messages, expected_messages);
        assert_eq!(stats.forwarded_midi_bytes, baseline.len() as u64);
        assert_eq!(stats.filtered_messages, 0);
        assert_eq!(stats.output_errors, 0);
    }
}

#[test]
fn fresh_cc7_cc18_and_mute() {
    assert!(FRESH.starts_with(&[0xb1, 7, 0, 0xb1, 18, 0x57]));
    assert!(FRESH.ends_with(&[0x91, 0, 0, 0xb1, 123, 0, 0xb1, 120, 0]));
    check_splits(FRESH, FRESH, 22, ParserStats::default());
}

fn check_audio(audio: &[u8], messages: u64) {
    let (playing, mute) = audio.split_at(audio.len() - 9);
    assert_eq!(mute, [0x91, 0, 0, 0xb1, 123, 0, 0xb1, 120, 0]);
    assert!(
        playing
            .chunks(3)
            .all(|frame| matches!(frame, [0xb1, 7 | 18, 0..=127]))
    );
    for cc in [7, 18] {
        assert!(
            playing
                .chunks_exact(3)
                .any(|frame| frame[1] == cc && frame[2] > 0)
        );
    }
    check_splits(audio, audio, messages, ParserStats::default());
}

#[test]
fn audio_profile_forwards_both_controllers_and_mute_at_every_split() {
    check_audio(include_bytes!("audio.uart"), 28);
    check_audio(include_bytes!("v2.3.1/audio.uart"), 24);
}

#[test]
fn saved_channel_pressure_then_cc_and_active_note_panic() {
    assert!(SAVED.windows(5).any(|w| w == [0xd2, 0x3f, 0xb2, 16, 0x52]));
    assert!(SAVED.windows(3).any(|w| w == [0x92, 0x54, 0x4a]));
    assert!(SAVED.ends_with(&[0x92, 0x54, 0, 0xb2, 123, 0, 0xb2, 120, 0]));
    check_splits(SAVED, SAVED, 64, ParserStats::default());
}

#[test]
fn running_status_restores_explicit_status_bytes() {
    check_splits(
        include_bytes!("running.uart"),
        FRESH,
        22,
        ParserStats {
            running_status_messages: 19,
            ..ParserStats::default()
        },
    );
}

#[test]
fn corrupt_startup_fragment_is_counted_and_dropped() {
    check_splits(
        include_bytes!("startup.uart"),
        FRESH,
        22,
        ParserStats {
            invalid_bytes: 1,
            truncated_messages: 1,
            ..ParserStats::default()
        },
    );
}

#[test]
fn v231_fresh_running_and_startup_streams_forward_the_same_messages() {
    let fresh = include_bytes!("v2.3.1/fresh.uart");
    assert!(fresh.starts_with(&[0xb1, 7, 0, 0xb1, 18, 0x57]));
    assert!(fresh.ends_with(&[0x91, 0, 0, 0xb1, 123, 0, 0xb1, 120, 0]));
    check_splits(fresh, fresh, 20, ParserStats::default());
    check_splits(
        include_bytes!("v2.3.1/running.uart"),
        fresh,
        20,
        ParserStats {
            running_status_messages: 17,
            ..ParserStats::default()
        },
    );
    check_splits(
        include_bytes!("v2.3.1/startup.uart"),
        fresh,
        20,
        ParserStats {
            invalid_bytes: 1,
            truncated_messages: 1,
            ..ParserStats::default()
        },
    );
}

#[test]
fn v231_saved_pressure_cc_and_note_release_survive_every_split() {
    let saved = include_bytes!("v2.3.1/saved.uart");
    assert!(saved.windows(5).any(|w| w == [0xd2, 0x51, 0xb2, 16, 0x54]));
    assert!(saved.windows(3).any(|w| w == [0x92, 0x54, 0x4a]));
    assert!(saved.ends_with(&[0x92, 0x54, 0, 0xb2, 123, 0, 0xb2, 120, 0]));
    check_splits(saved, saved, 62, ParserStats::default());
}

#[test]
fn rc3_fresh_and_saved_channels_survive_every_split() {
    check_audio(include_bytes!("v2.4.0-rc.3/fresh.uart"), 20);
    check_audio(include_bytes!("v2.4.0-rc.3/audio.uart"), 25);
    let saved: [(&[u8], u64, u8); 2] = [
        (include_bytes!("v2.4.0-rc.3/saved.uart"), 61, 83),
        (include_bytes!("v2.4.0-rc.3/audio-saved.uart"), 65, 84),
    ];
    for (bytes, messages, last_key) in saved {
        assert!(bytes.starts_with(&[0xb2, 11, 0, 0xb2, 16, 0x57, 0xb2, 48]));
        assert!(bytes.ends_with(&[0x92, last_key, 0, 0xb2, 123, 0, 0xb2, 120, 0]));
        assert!(bytes.chunks(3).all(|frame| matches!(
            frame,
            [0x92 | 0xe2, 0..=127, 0..=127] | [0xb2, 11 | 16 | 48 | 120 | 123, 0..=127]
        )));
        assert!(bytes.chunks_exact(3).any(|f| f[0] == 0xe2));
        assert!(
            bytes
                .chunks_exact(3)
                .any(|f| f[0] == 0x92 && f[1] == last_key && f[2] > 0)
        );
        check_splits(bytes, bytes, messages, ParserStats::default());
    }
}
