use super::{channel_message, data_count, universal_sysex, Message};
/// Byte-stream decoder for MIDI DIN/USB adapter payloads. Realtime bytes can
/// appear between data bytes; long/unknown SysEx is consumed without storage.
pub struct LiveDecoder {
    running: u8,
    status: u8,
    first: u8,
    count: u8,
    need: u8,
    sysex: bool,
    buf: [u8; 7],
    len: usize,
}
impl Default for LiveDecoder {
    fn default() -> Self {
        Self::new()
    }
}
impl LiveDecoder {
    pub const fn new() -> Self {
        Self {
            running: 0,
            status: 0,
            first: 0,
            count: 0,
            need: 0,
            sysex: false,
            buf: [0; 7],
            len: 0,
        }
    }
    pub fn push(&mut self, b: u8) -> Option<Message> {
        if b >= 0xf8 {
            return if b == 0xff {
                *self = Self::new();
                Some(Message::GmReset)
            } else {
                None
            };
        }
        if self.sysex {
            if b == 0xf7 {
                self.sysex = false;
                if self.len < 7 {
                    self.buf[self.len] = b;
                    self.len += 1;
                    return Some(universal_sysex(&self.buf[..self.len]));
                }
                return Some(Message::Other);
            }
            if b < 128 {
                if self.len < 7 {
                    self.buf[self.len] = b;
                    self.len += 1;
                }
                return None;
            }
            self.sysex = false;
        }
        if b & 128 != 0 {
            self.count = 0;
            if b < 0xf0 {
                self.running = b;
                self.status = b;
                self.need = data_count(b);
            } else {
                self.running = 0;
                self.status = b;
                self.need = match b {
                    0xf1 | 0xf3 => 1,
                    0xf2 => 2,
                    _ => 0,
                };
                if b == 0xf0 {
                    self.sysex = true;
                    self.len = 0;
                }
            }
            return None;
        }
        if self.need == 0 {
            if self.running == 0 {
                return None;
            }
            self.status = self.running;
            self.need = data_count(self.running);
            self.count = 0;
        }
        self.count += 1;
        if self.count == 1 {
            self.first = b;
        }
        if self.count < self.need {
            return None;
        }
        let status = self.status;
        self.need = 0;
        self.count = 0;
        if status < 0xf0 {
            Some(channel_message(
                status,
                self.first,
                if data_count(status) == 2 { b } else { 0 },
            ))
        } else {
            None
        }
    }
}
