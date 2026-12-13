//! MIDI 1.0 messages as Universal MIDI Packets on group zero.

use anyhow::{Result, bail, ensure};

/// Emit native integer words in packet order. The parser has already expanded
/// running status and extracted interleaved real-time messages.
pub(super) fn encode(
    bytes: &[u8],
    mut emit: impl FnMut(u32, Option<u32>) -> Result<()>,
) -> Result<()> {
    let header = match bytes {
        [0x80..=0xBF | 0xE0..=0xEF, _, _] | [0xC0..=0xDF, _] => 0x20,
        [0xF1 | 0xF3, _] | [0xF2, _, _] | [0xF6 | 0xF8 | 0xFA..=0xFC | 0xFE | 0xFF] => 0x10,
        [0xF0, payload @ .., 0xF7] => return encode_sysex(payload, emit),
        _ => bail!("invalid MIDI 1.0 message status or length"),
    };
    ensure!(
        bytes[1..].iter().all(|&b| b < 0x80),
        "invalid MIDI data byte"
    );
    let mut packet = [header, 0, 0, 0];
    packet[1..=bytes.len()].copy_from_slice(bytes);
    emit(u32::from_be_bytes(packet), None)
}

fn encode_sysex(
    mut payload: &[u8],
    mut emit: impl FnMut(u32, Option<u32>) -> Result<()>,
) -> Result<()> {
    // Check the entire payload before sending a Start packet to the receiver.
    ensure!(
        payload.iter().all(|&b| b < 0x80),
        "invalid SysEx7 data byte"
    );
    let mut first = true;
    loop {
        let (chunk, rest) = payload.split_at(payload.len().min(6));
        let status = match (first, rest.is_empty()) {
            (true, true) => 0x00,   // Complete, including an empty F0 F7
            (true, false) => 0x10,  // Start
            (false, false) => 0x20, // Continue
            (false, true) => 0x30,  // End
        };
        let mut packet = [0; 8];
        packet[0] = 0x30;
        packet[1] = status | u8::try_from(chunk.len())?;
        packet[2..2 + chunk.len()].copy_from_slice(chunk);
        emit(
            u32::from_be_bytes(packet[..4].try_into()?),
            Some(u32::from_be_bytes(packet[4..].try_into()?)),
        )?;
        if rest.is_empty() {
            return Ok(());
        }
        first = false;
        payload = rest;
    }
}

#[cfg(test)]
mod tests {
    use super::encode;
    use crate::parser::MidiParser;

    fn packets(bytes: &[u8]) -> Vec<(u32, Option<u32>)> {
        let mut result = Vec::new();
        encode(bytes, |word, next| {
            result.push((word, next));
            Ok(())
        })
        .unwrap();
        result
    }

    fn check_short(bytes: &[u8], header: u8) {
        let output = packets(bytes);
        let &[(word, None)] = output.as_slice() else {
            panic!("expected one 32-bit packet for {bytes:02X?}");
        };
        let packet = word.to_be_bytes();
        assert_eq!(packet[0], header);
        assert_eq!(&packet[1..=bytes.len()], bytes);
        assert!(packet[1 + bytes.len()..].iter().all(|&b| b == 0));
        reject(&bytes[..bytes.len() - 1]);
        reject(&[bytes, &[0]].concat());
    }

    fn reject(bytes: &[u8]) {
        assert!(encode(bytes, |_, _| panic!("emitted invalid {bytes:02X?}")).is_err());
    }

    #[test]
    fn every_channel_and_voice_status_round_trips_with_exact_length() {
        for channel in 0..16 {
            for status in [0x80, 0x90, 0xA0, 0xB0, 0xE0] {
                for (a, b) in [(0, 127), (127, 0), (18, 65)] {
                    check_short(&[status | channel, a, b], 0x20);
                }
            }
            for status in [0xC0, 0xD0] {
                check_short(&[status | channel, 127], 0x20);
            }
        }
    }

    #[test]
    fn every_defined_system_common_and_realtime_status_round_trips() {
        check_short(&[0xF1, 0x43], 0x10);
        check_short(&[0xF2, 0x01, 0x7F], 0x10);
        check_short(&[0xF3, 0x02], 0x10);
        for status in [0xF6, 0xF8, 0xFA, 0xFB, 0xFC, 0xFE, 0xFF] {
            check_short(&[status], 0x10);
        }
    }

    #[test]
    fn parser_expands_running_status_and_separates_realtime_before_encoding() {
        let messages = MidiParser::default().feed_slice(&[
            0xB1, 18, 64, 7, 0xF8, 65, 0xF0, 0x7D, 0xFE, 1, 2, 3, 4, 5, 6, 0xF7,
        ]);
        let output: Vec<_> = messages
            .iter()
            .flat_map(|m| packets(m.as_bytes()))
            .collect();
        assert_eq!(
            output,
            [
                (0x20B1_1240, None),
                (0x10F8_0000, None),
                (0x20B1_0741, None),
                (0x10FE_0000, None),
                (0x3016_7D01, Some(0x0203_0405)),
                (0x3031_0600, Some(0)),
            ]
        );
    }

    #[test]
    fn sysex7_round_trips_empty_boundaries_and_parser_limit() {
        for size in (0..=25).chain([64 * 1024 - 2]) {
            let mut bytes = vec![0xF0];
            bytes.extend((0..=127).cycle().take(size));
            bytes.push(0xF7);
            let messages = MidiParser::default().feed_slice(&bytes);
            assert_eq!(messages.len(), 1);
            let output = packets(messages[0].as_bytes());
            assert_eq!(output.len(), size.div_ceil(6).max(1));
            let mut decoded = vec![0xF0];
            for (i, (word, next)) in output.iter().enumerate() {
                let [header, descriptor, d1, d2] = word.to_be_bytes();
                let [d3, d4, d5, d6] = next.unwrap().to_be_bytes();
                let data = [d1, d2, d3, d4, d5, d6];
                assert_eq!(header, 0x30);
                let status = if size <= 6 {
                    0
                } else if i == 0 {
                    1
                } else if i + 1 == output.len() {
                    3
                } else {
                    2
                };
                assert_eq!(descriptor >> 4, status);
                let count = usize::from(descriptor & 0x0F);
                assert_eq!(count, (size - 6 * i).min(6));
                decoded.extend_from_slice(&data[..count]);
                assert!(data[count..].iter().all(|&b| b == 0));
            }
            decoded.push(0xF7);
            assert_eq!(decoded, bytes);
        }
    }

    #[test]
    fn malformed_input_never_emits_even_a_partial_packet() {
        for status in [0, 0x7F, 0xF4, 0xF5, 0xF7, 0xF9, 0xFD] {
            reject(&[status]);
        }
        reject(&[0xC0, 0x80]);
        reject(&[0xB0, 0xFF, 0]);
        reject(&[0xF2, 1, 0xF7]);
        reject(&[0xF0]);
        reject(&[0xF0, 1, 2]);
        reject(&[0xF0, 1, 2, 3, 4, 5, 6, 0x80, 0xF7]);
        reject(&[0xF0, 0xF7, 0xF7]);
    }

    #[test]
    fn stops_at_first_failed_packet_and_preserves_the_error() {
        let mut calls = 0;
        let error = encode(
            &[0xF0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 0xF7],
            |_, _| {
                calls += 1;
                anyhow::ensure!(calls != 2, "endpoint disconnected");
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(calls, 2);
        assert_eq!(error.to_string(), "endpoint disconnected");
    }
}
