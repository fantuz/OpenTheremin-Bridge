//! A bounded, byte-at-a-time MIDI 1.0 stream parser.
//!
//! Serial reads may split messages at any byte boundary.  This parser keeps the
//! framing state between reads, understands running status, and emits real-time
//! messages immediately without disturbing the message that surrounds them.

const DEFAULT_MAX_SYSEX_LEN: usize = 64 * 1024;

/// One complete MIDI 1.0 message.
///
/// Short messages stay inline so the normal `OpenTheremin` CC path does not
/// allocate.  Only System Exclusive messages own a variable-sized buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MidiMessage {
    Short { bytes: [u8; 3], len: u8 },
    SysEx(Vec<u8>),
}

impl MidiMessage {
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Short { bytes, len } => &bytes[..usize::from(*len)],
            Self::SysEx(bytes) => bytes,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.as_bytes().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    fn short(status: u8, data: &[u8]) -> Self {
        debug_assert!(data.len() <= 2);
        let mut bytes = [0; 3];
        bytes[0] = status;
        bytes[1..=data.len()].copy_from_slice(data);
        Self::Short {
            bytes,
            len: u8::try_from(data.len() + 1).expect("short MIDI message length fits in u8"),
        }
    }
}

/// Monotonic diagnostics for one parser instance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParserStats {
    pub bytes_received: u64,
    pub messages_emitted: u64,
    pub invalid_bytes: u64,
    pub truncated_messages: u64,
    pub sysex_overflows: u64,
    pub running_status_messages: u64,
}

/// Stateful MIDI byte-stream decoder.
#[derive(Debug)]
pub struct MidiParser {
    max_sysex_len: usize,
    running_status: Option<u8>,
    pending_status: Option<u8>,
    pending_data: [u8; 2],
    pending_len: usize,
    expected_data_len: usize,
    pending_from_running_status: bool,
    sysex: Vec<u8>,
    in_sysex: bool,
    discarding_sysex: bool,
    stats: ParserStats,
}

impl Default for MidiParser {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SYSEX_LEN)
    }
}

impl MidiParser {
    /// Creates a parser with a maximum complete `SysEx` size, including `F0` and
    /// `F7`.  The limit must leave room for both framing bytes.
    ///
    /// # Panics
    ///
    /// Panics when `max_sysex_len` is smaller than the two framing bytes.
    #[must_use]
    pub fn new(max_sysex_len: usize) -> Self {
        assert!(
            max_sysex_len >= 2,
            "maximum SysEx length must accommodate F0 and F7"
        );
        Self {
            max_sysex_len,
            running_status: None,
            pending_status: None,
            pending_data: [0; 2],
            pending_len: 0,
            expected_data_len: 0,
            pending_from_running_status: false,
            sysex: Vec::new(),
            in_sysex: false,
            discarding_sysex: false,
            stats: ParserStats::default(),
        }
    }

    /// Feeds one byte and returns at most one completed message.
    ///
    /// A byte cannot complete two messages: real-time bytes are emitted on
    /// their own and leave any surrounding partial message untouched.
    pub fn push(&mut self, byte: u8) -> Option<MidiMessage> {
        self.stats.bytes_received = self.stats.bytes_received.saturating_add(1);
        self.process_byte(byte)
    }

    /// Alias for [`Self::push`] that reads naturally in byte-oriented callers.
    pub fn feed(&mut self, byte: u8) -> Option<MidiMessage> {
        self.push(byte)
    }

    /// Convenience helper for serial read buffers.
    pub fn feed_slice(&mut self, bytes: &[u8]) -> Vec<MidiMessage> {
        bytes.iter().filter_map(|byte| self.feed(*byte)).collect()
    }

    #[must_use]
    pub const fn stats(&self) -> ParserStats {
        self.stats
    }

    /// Drops framing state after a disconnect while retaining diagnostics.
    /// An unfinished message is recorded as truncated.
    pub fn reset_stream(&mut self) {
        if self.has_partial_message() {
            self.stats.truncated_messages = self.stats.truncated_messages.saturating_add(1);
        }
        self.running_status = None;
        self.clear_pending();
        self.sysex.clear();
        self.in_sysex = false;
        self.discarding_sysex = false;
    }

    /// Alias for [`Self::reset_stream`] used by reconnect loops.
    pub fn reset(&mut self) {
        self.reset_stream();
    }

    pub fn clear_stats(&mut self) {
        self.stats = ParserStats::default();
    }

    fn process_byte(&mut self, byte: u8) -> Option<MidiMessage> {
        if is_realtime(byte) {
            return Some(self.emit(MidiMessage::short(byte, &[])));
        }
        if is_reserved_realtime(byte) {
            self.invalid_byte();
            return None;
        }

        if self.in_sysex {
            return self.process_sysex_byte(byte);
        }

        if byte & 0x80 != 0 {
            return self.begin_status(byte);
        }

        self.process_data_byte(byte)
    }

    fn process_sysex_byte(&mut self, byte: u8) -> Option<MidiMessage> {
        if byte == 0xF7 {
            self.in_sysex = false;
            if self.discarding_sysex {
                self.discarding_sysex = false;
                self.sysex.clear();
                return None;
            }
            self.sysex.push(byte);
            let bytes = std::mem::take(&mut self.sysex);
            return Some(self.emit(MidiMessage::SysEx(bytes)));
        }

        if byte & 0x80 != 0 {
            self.stats.truncated_messages = self.stats.truncated_messages.saturating_add(1);
            self.in_sysex = false;
            self.discarding_sysex = false;
            self.sysex.clear();
            return self.begin_status(byte);
        }

        if self.discarding_sysex {
            return None;
        }

        // Keep one slot for the terminating F7 so every emitted message obeys
        // the configured complete-message limit.
        if self.sysex.len() >= self.max_sysex_len - 1 {
            self.stats.sysex_overflows = self.stats.sysex_overflows.saturating_add(1);
            self.discarding_sysex = true;
            self.sysex.clear();
            return None;
        }

        self.sysex.push(byte);
        None
    }

    fn begin_status(&mut self, status: u8) -> Option<MidiMessage> {
        if self.pending_status.is_some() {
            self.stats.truncated_messages = self.stats.truncated_messages.saturating_add(1);
        }
        self.clear_pending();

        match status {
            0x80..=0xEF => {
                self.running_status = Some(status);
                self.start_pending(status, channel_data_len(status), false);
                None
            }
            0xF0 => {
                self.running_status = None;
                self.in_sysex = true;
                self.discarding_sysex = false;
                self.sysex.clear();
                self.sysex.push(status);
                None
            }
            0xF1 | 0xF3 => {
                self.running_status = None;
                self.start_pending(status, 1, false);
                None
            }
            0xF2 => {
                self.running_status = None;
                self.start_pending(status, 2, false);
                None
            }
            0xF6 => {
                self.running_status = None;
                Some(self.emit(MidiMessage::short(status, &[])))
            }
            // F7 is meaningful only as the end of an active SysEx. F4 and F5
            // are undefined System Common statuses.
            0xF4 | 0xF5 | 0xF7 => {
                self.running_status = None;
                self.invalid_byte();
                None
            }
            _ => unreachable!("real-time statuses are handled before begin_status"),
        }
    }

    fn process_data_byte(&mut self, byte: u8) -> Option<MidiMessage> {
        if self.pending_status.is_none() {
            let Some(status) = self.running_status else {
                self.invalid_byte();
                return None;
            };
            self.start_pending(status, channel_data_len(status), true);
        }

        self.pending_data[self.pending_len] = byte;
        self.pending_len += 1;
        if self.pending_len < self.expected_data_len {
            return None;
        }

        let status = self
            .pending_status
            .expect("a pending message always has a status");
        let used_running_status = self.pending_from_running_status;
        let message = MidiMessage::short(status, &self.pending_data[..self.pending_len]);
        self.clear_pending();

        if used_running_status {
            self.stats.running_status_messages =
                self.stats.running_status_messages.saturating_add(1);
        }
        Some(self.emit(message))
    }

    fn start_pending(&mut self, status: u8, expected_data_len: usize, from_running_status: bool) {
        debug_assert!((1..=2).contains(&expected_data_len));
        self.pending_status = Some(status);
        self.pending_len = 0;
        self.expected_data_len = expected_data_len;
        self.pending_from_running_status = from_running_status;
    }

    fn clear_pending(&mut self) {
        self.pending_status = None;
        self.pending_len = 0;
        self.expected_data_len = 0;
        self.pending_from_running_status = false;
    }

    fn has_partial_message(&self) -> bool {
        self.pending_status.is_some() || self.in_sysex
    }

    fn invalid_byte(&mut self) {
        self.stats.invalid_bytes = self.stats.invalid_bytes.saturating_add(1);
    }

    fn emit(&mut self, message: MidiMessage) -> MidiMessage {
        self.stats.messages_emitted = self.stats.messages_emitted.saturating_add(1);
        message
    }
}

const fn channel_data_len(status: u8) -> usize {
    match status & 0xF0 {
        0xC0 | 0xD0 => 1,
        _ => 2,
    }
}

const fn is_realtime(byte: u8) -> bool {
    matches!(byte, 0xF8 | 0xFA | 0xFB | 0xFC | 0xFE | 0xFF)
}

const fn is_reserved_realtime(byte: u8) -> bool {
    matches!(byte, 0xF9 | 0xFD)
}

#[cfg(test)]
mod tests {
    use super::{MidiMessage, MidiParser};

    fn bytes(messages: &[MidiMessage]) -> Vec<Vec<u8>> {
        messages
            .iter()
            .map(|message| message.as_bytes().to_vec())
            .collect()
    }

    #[test]
    fn parses_channel_lengths_and_running_status() {
        let mut parser = MidiParser::default();
        let messages = parser.feed_slice(&[
            0xB1, 0x07, 0x40, 0x12, 0x20, 0xC1, 0x05, 0x06, 0xD1, 0x7F, 0x45, 0xE1, 0x00, 0x40,
        ]);

        assert_eq!(
            bytes(&messages),
            vec![
                vec![0xB1, 0x07, 0x40],
                vec![0xB1, 0x12, 0x20],
                vec![0xC1, 0x05],
                vec![0xC1, 0x06],
                vec![0xD1, 0x7F],
                vec![0xD1, 0x45],
                vec![0xE1, 0x00, 0x40],
            ]
        );
        assert_eq!(parser.stats().running_status_messages, 3);
    }

    #[test]
    fn realtime_does_not_disturb_partial_or_running_status() {
        let mut parser = MidiParser::default();
        let messages = parser.feed_slice(&[0x91, 0x3C, 0xF8, 0x64, 0x3D, 0xFE, 0x65, 0xFC]);

        assert_eq!(
            bytes(&messages),
            vec![
                vec![0xF8],
                vec![0x91, 0x3C, 0x64],
                vec![0xFE],
                vec![0x91, 0x3D, 0x65],
                vec![0xFC],
            ]
        );
    }

    #[test]
    fn parses_system_common_and_cancels_running_status() {
        let mut parser = MidiParser::default();
        let messages = parser.feed_slice(&[
            0xB0, 0x07, 0x20, 0xF1, 0x02, 0x33, 0xF2, 0x01, 0x02, 0xF3, 0x05, 0xF6,
        ]);

        assert_eq!(
            bytes(&messages),
            vec![
                vec![0xB0, 0x07, 0x20],
                vec![0xF1, 0x02],
                vec![0xF2, 0x01, 0x02],
                vec![0xF3, 0x05],
                vec![0xF6],
            ]
        );
        assert_eq!(parser.stats().invalid_bytes, 1);
    }

    #[test]
    fn parses_sysex_with_interleaved_realtime() {
        let mut parser = MidiParser::new(16);
        let messages = parser.feed_slice(&[0xF0, 0x01, 0xF8, 0x02, 0xFE, 0x03, 0xF7]);

        assert_eq!(
            bytes(&messages),
            vec![vec![0xF8], vec![0xFE], vec![0xF0, 0x01, 0x02, 0x03, 0xF7]]
        );
    }

    #[test]
    fn drops_oversize_sysex_until_eox_then_recovers() {
        let mut parser = MidiParser::new(4);
        let messages = parser.feed_slice(&[
            0xF0, 0x01, 0x02, 0x03, 0x04, 0xF8, 0x05, 0xF7, 0xB1, 0x12, 0x44,
        ]);

        assert_eq!(bytes(&messages), vec![vec![0xF8], vec![0xB1, 0x12, 0x44]]);
        assert_eq!(parser.stats().sysex_overflows, 1);
    }

    #[test]
    fn parses_empty_and_exact_limit_sysex() {
        let mut parser = MidiParser::new(4);
        assert_eq!(
            bytes(&parser.feed_slice(&[0xF0, 0xF7])),
            vec![vec![0xF0, 0xF7]]
        );
        assert_eq!(
            bytes(&parser.feed_slice(&[0xF0, 0x01, 0x02, 0xF7])),
            vec![vec![0xF0, 0x01, 0x02, 0xF7]]
        );
        assert_eq!(parser.stats().sysex_overflows, 0);
    }

    #[test]
    fn reset_counts_and_clears_unterminated_sysex() {
        let mut parser = MidiParser::new(8);
        assert_eq!(parser.feed_slice(&[0xF0, 0x01, 0x02]), Vec::new());
        parser.reset_stream();
        assert_eq!(parser.stats().truncated_messages, 1);
        assert_eq!(
            bytes(&parser.feed_slice(&[0x90, 0x3C, 0x40])),
            vec![vec![0x90, 0x3C, 0x40]]
        );
    }

    #[test]
    fn status_resynchronizes_an_overflowed_sysex_without_waiting_for_eox() {
        let mut parser = MidiParser::new(4);
        assert!(
            parser
                .feed_slice(&[0xF0, 0x01, 0x02, 0x03, 0x90, 0x3C, 0x40])
                .iter()
                .any(|message| message.as_bytes() == [0x90, 0x3C, 0x40])
        );
        assert_eq!(parser.stats().sysex_overflows, 1);
        assert_eq!(parser.stats().truncated_messages, 1);
    }

    #[test]
    fn a_new_status_truncates_and_resynchronizes() {
        let mut parser = MidiParser::default();
        let messages =
            parser.feed_slice(&[0x90, 0x3C, 0xB1, 0x07, 0x40, 0xF0, 0x01, 0xE1, 0x00, 0x40]);

        assert_eq!(
            bytes(&messages),
            vec![vec![0xB1, 0x07, 0x40], vec![0xE1, 0x00, 0x40]]
        );
        assert_eq!(parser.stats().truncated_messages, 2);
    }

    #[test]
    fn reset_records_partial_message_and_preserves_counters() {
        let mut parser = MidiParser::default();
        assert!(parser.feed(0x90).is_none());
        assert!(parser.feed(0x3C).is_none());
        parser.reset_stream();

        assert_eq!(parser.stats().bytes_received, 2);
        assert_eq!(parser.stats().truncated_messages, 1);
        assert!(parser.feed(0x40).is_none());
        assert_eq!(parser.stats().invalid_bytes, 1);
    }

    #[test]
    fn reserved_and_stray_bytes_are_counted_without_losing_pending_state() {
        let mut parser = MidiParser::default();
        let messages = parser.feed_slice(&[0x01, 0x90, 0x3C, 0xF9, 0xFD, 0x7F, 0xF7]);

        assert_eq!(bytes(&messages), vec![vec![0x90, 0x3C, 0x7F]]);
        assert_eq!(parser.stats().invalid_bytes, 4);
    }
}
