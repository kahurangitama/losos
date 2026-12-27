//! MIDI 1.0 / General MIDI 1 playback with fixed capacity and no allocator.
mod gm;
mod live;
mod sample_bank;
mod sample_data;
mod smf;
mod voice;
pub use gm::{drum_name, program_name, DRUM_NAMES, PROGRAM_NAMES};
pub use live::LiveDecoder;
pub use sample_bank::{region_for, waveform, Bank, Whole, PCM_LEN, REGION_COUNT};
pub use smf::{Format, MidiSource, Scheduled, SliceSource, Smf, SmfPlayer, Timing};
pub use voice::{Channel, GmSynth, MAX_GM_VOICES};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiError {
    Truncated,
    Header,
    Format,
    Timing,
    TrackLimit,
    Track,
    Vlq,
    Status,
    Data,
    Tempo,
    Overflow,
    Voices,
    Rate,
    Pattern,
    Io,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    NoteOff {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    NoteOn {
        channel: u8,
        key: u8,
        velocity: u8,
    },
    PolyPressure {
        channel: u8,
        key: u8,
        pressure: u8,
    },
    Control {
        channel: u8,
        controller: u8,
        value: u8,
    },
    Program {
        channel: u8,
        program: u8,
    },
    Pressure {
        channel: u8,
        pressure: u8,
    },
    Bend {
        channel: u8,
        value: u16,
    },
    Tempo(u32),
    GmReset,
    MasterVolume(u16),
    EndTrack,
    Other,
}
fn channel_message(status: u8, a: u8, b: u8) -> Message {
    let channel = status & 15;
    match status >> 4 {
        8 => Message::NoteOff {
            channel,
            key: a,
            velocity: b,
        },
        9 if b == 0 => Message::NoteOff {
            channel,
            key: a,
            velocity: 0,
        },
        9 => Message::NoteOn {
            channel,
            key: a,
            velocity: b,
        },
        10 => Message::PolyPressure {
            channel,
            key: a,
            pressure: b,
        },
        11 => Message::Control {
            channel,
            controller: a,
            value: b,
        },
        12 => Message::Program {
            channel,
            program: a,
        },
        13 => Message::Pressure {
            channel,
            pressure: a,
        },
        14 => Message::Bend {
            channel,
            value: (a as u16) | ((b as u16) << 7),
        },
        _ => Message::Other,
    }
}
fn data_count(status: u8) -> u8 {
    match status >> 4 {
        12 | 13 => 1,
        8..=14 => 2,
        _ => 0,
    }
}
fn universal_sysex(data: &[u8]) -> Message {
    // Universal non-real-time GM System On and GM System Off return the GM bank.
    if data.len() == 5
        && data[0] == 0x7e
        && data[2] == 9
        && (data[3] == 1 || data[3] == 2)
        && data[4] == 0xf7
    {
        Message::GmReset
    } else if data.len() == 7
        && data[0] == 0x7f
        && data[2] == 4
        && data[3] == 1
        && data[4] < 128
        && data[5] < 128
        && data[6] == 0xf7
    {
        Message::MasterVolume(data[4] as u16 | ((data[5] as u16) << 7))
    } else {
        Message::Other
    }
}
