use opentheremin_bridge::parser::{MidiMessage, MidiParser};
use proptest::prelude::*;

fn parse(bytes: &[u8], max_sysex_len: usize) -> Vec<MidiMessage> {
    let mut parser = MidiParser::new(max_sysex_len);
    parser.feed_slice(bytes)
}

proptest! {
    #[test]
    fn arbitrary_input_never_emits_malformed_messages(input in prop::collection::vec(any::<u8>(), 0..4096)) {
        let max_sysex_len = 32;
        for message in parse(&input, max_sysex_len) {
            let bytes = message.as_bytes();
            prop_assert!(!bytes.is_empty());
            prop_assert!(bytes[0] & 0x80 != 0);
            prop_assert!(bytes.len() <= max_sysex_len);

            match &message {
                MidiMessage::Short { len, .. } => {
                    prop_assert!((1..=3).contains(len));
                    prop_assert!(bytes[1..].iter().all(|byte| byte & 0x80 == 0));
                }
                MidiMessage::SysEx(_) => {
                    prop_assert_eq!(bytes[0], 0xF0);
                    prop_assert_eq!(*bytes.last().expect("SysEx is non-empty"), 0xF7);
                    prop_assert!(bytes[1..bytes.len() - 1].iter().all(|byte| byte & 0x80 == 0));
                }
            }
        }
    }

    #[test]
    fn arbitrary_serial_chunking_does_not_change_results(
        input in prop::collection::vec(any::<u8>(), 0..2048),
        split_points in prop::collection::vec(any::<usize>(), 0..64),
    ) {
        let expected = parse(&input, 128);
        let mut actual_parser = MidiParser::new(128);
        let mut actual = Vec::new();
        let mut cursor = 0;

        for point in split_points {
            if cursor == input.len() {
                break;
            }
            let width = point % (input.len() - cursor + 1);
            let end = cursor + width;
            actual.extend(actual_parser.feed_slice(&input[cursor..end]));
            cursor = end;
        }
        actual.extend(actual_parser.feed_slice(&input[cursor..]));

        prop_assert_eq!(actual, expected);
    }

    #[test]
    fn complete_channel_messages_round_trip(
        family in prop_oneof![Just(0x80_u8), Just(0x90), Just(0xA0), Just(0xB0), Just(0xE0)],
        channel in 0_u8..16,
        data_one in 0_u8..128,
        data_two in 0_u8..128,
    ) {
        let input = [family | channel, data_one, data_two];
        let output = parse(&input, 16);
        prop_assert_eq!(output.len(), 1);
        prop_assert_eq!(output[0].as_bytes(), input);
    }

    #[test]
    fn complete_two_byte_messages_round_trip(
        family in prop_oneof![Just(0xC0_u8), Just(0xD0)],
        channel in 0_u8..16,
        data in 0_u8..128,
    ) {
        let input = [family | channel, data];
        let output = parse(&input, 16);
        prop_assert_eq!(output.len(), 1);
        prop_assert_eq!(output[0].as_bytes(), input);
    }
}
