//! Tests of the original project.
use losos_audio::midi::*;
/// The samples as the package carries them.
static PCM: &[u8] = include_bytes!("../../samples.pcm");
fn bank() -> Whole<'static> {
    Whole(PCM)
}
fn smf(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut b = b"MThd\0\0\0\x06".to_vec();
    b.extend(format.to_be_bytes());
    b.extend((tracks.len() as u16).to_be_bytes());
    b.extend(division.to_be_bytes());
    for t in tracks {
        b.extend(b"MTrk");
        b.extend((t.len() as u32).to_be_bytes());
        b.extend(*t);
    }
    b
}
const EOT: [u8; 4] = [0, 255, 47, 0];
const NOTE: [u8; 13] = [0, 0x90, 60, 100, 0x83, 0x60, 60, 0, 0, 255, 47, 0, 0]; // last zero after EOT is ignored
fn on(ch: u8, key: u8) -> Message {
    Message::NoteOn {
        channel: ch,
        key,
        velocity: 110,
    }
}
fn cc(ch: u8, controller: u8, value: u8) -> Message {
    Message::Control {
        channel: ch,
        controller,
        value,
    }
}
fn off(ch: u8, key: u8) -> Message {
    Message::NoteOff {
        channel: ch,
        key,
        velocity: 0,
    }
}
#[test]
fn format0_running_status_and_tempo() {
    let file = smf(0, 480, &[&NOTE]);
    let mut r = Smf::<_, 4>::new(SliceSource(&file), 16000, 0).unwrap();
    assert_eq!(r.track_count(), 1);
    assert_eq!(r.duration().unwrap(), 8000);
    let a = r.next_event().unwrap().unwrap();
    assert_eq!(a.sample, 0);
    assert_eq!(a.message, on(0, 60).with_velocity(100));
    let b = r.next_event().unwrap().unwrap();
    assert_eq!(b.sample, 8000);
    assert_eq!(b.message, off(0, 60));
    assert_eq!(r.next_event().unwrap().unwrap().message, Message::EndTrack);
    assert!(r.next_event().unwrap().is_none());
}
trait Velocity {
    fn with_velocity(self, v: u8) -> Self;
}
impl Velocity for Message {
    fn with_velocity(self, v: u8) -> Self {
        match self {
            Message::NoteOn { channel, key, .. } => Message::NoteOn {
                channel,
                key,
                velocity: v,
            },
            _ => self,
        }
    }
}
#[test]
fn format1_merge_tempo_and_fraction() {
    // track 0: 500000 us initially, change to 250000 after 480 ticks; track 1 has two quarter notes.
    let tempo = [
        0, 255, 81, 3, 7, 161, 32, 0x83, 0x60, 255, 81, 3, 3, 208, 144, 0x83, 0x60, 255, 47, 0,
    ];
    let notes = [
        0, 144, 60, 100, 0x83, 0x60, 128, 60, 0, 0, 144, 62, 100, 0x83, 0x60, 128, 62, 0, 0, 255,
        47, 0,
    ];
    let file = smf(1, 480, &[&tempo, &notes]);
    let mut r = Smf::<_, 4>::new(SliceSource(&file), 22050, 0).unwrap();
    assert_eq!(r.duration().unwrap(), 16537);
    let mut time = 0;
    while let Some(e) = r.next_event().unwrap() {
        assert!(e.sample >= time);
        time = e.sample;
    }
    assert_eq!(time, 16537);
    // 7 PPQN: fractional remainder must not drift.
    let mut t = vec![0, 192, 0];
    for _ in 0..7 {
        t.extend([1, 192, 0]);
    }
    t.extend(EOT);
    let f = smf(0, 7, &[&t]);
    let mut r = Smf::<_, 1>::new(SliceSource(&f), 22050, 0).unwrap();
    assert_eq!(r.duration().unwrap(), 11025);
}
#[test]
fn format2_and_smpte() {
    let long = [0, 144, 60, 100, 0x87, 0x40, 128, 60, 0, 0, 255, 47, 0];
    let f = smf(2, 480, &[&NOTE, &long]);
    let mut a = Smf::<_, 2>::new(SliceSource(&f), 16000, 0).unwrap();
    let mut b = Smf::<_, 2>::new(SliceSource(&f), 16000, 1).unwrap();
    assert_eq!(a.duration().unwrap(), 8000);
    assert_eq!(b.duration().unwrap(), 16000);
    assert!(Smf::<_, 2>::new(SliceSource(&f), 16000, 2).is_err());
    let f = smf(0, 0xe728, &[&NOTE]); // -25 fps x 40 = 1000 ticks/sec
    let mut r = Smf::<_, 1>::new(SliceSource(&f), 16000, 0).unwrap();
    assert_eq!(r.duration().unwrap(), 7680);
    let f = smf(0, 0xe350, &[&NOTE]);
    let mut r = Smf::<_, 1>::new(SliceSource(&f), 48000, 0).unwrap();
    assert_eq!(r.duration().unwrap(), 9609); // 29.97 fps
}
#[test]
fn malformed_inputs() {
    let good = smf(0, 480, &[&NOTE[..12]]);
    for n in 0..good.len() {
        assert!(
            SmfPlayer::<_, 2, 8>::new(SliceSource(&good[..n]), 16000, 0).is_err(),
            "prefix {n}"
        );
    }
    let cases: [&[u8]; 7] = [
        &[0x81, 0x81, 0x81, 0x81, 0, 255, 47, 0],
        &[0, 60, 100, 0, 255, 47, 0],
        &[0, 144, 60, 128, 0, 255, 47, 0],
        &[0, 255, 81, 3, 0, 0, 0, 0, 255, 47, 0],
        &[0, 144, 60, 100],
        &[0, 255, 47, 1, 0],
        &[0, 240, 9, 1, 2],
    ];
    for t in cases {
        let f = smf(0, 480, &[t]);
        assert!(SmfPlayer::<_, 2, 8>::new(SliceSource(&f), 16000, 0).is_err());
    }
    let f = smf(1, 480, &[&EOT, &EOT]);
    assert!(Smf::<_, 1>::new(SliceSource(&f), 16000, 0).is_err());
}
#[test]
fn all_128_programs_and_47_drums() {
    let mut s = GmSynth::<24>::new(16000).unwrap();
    let mut hashes = Vec::new();
    let mut a = [0i16; 4096];
    for program in 0..128u8 {
        s.reset();
        s.message(Message::Program {
            channel: 0,
            program,
        }, &mut bank());
        s.message(on(0, 60), &mut bank());
        s.render(&mut a, PCM);
        assert!(a.iter().any(|&x| x != 0), "program {program}");
        assert!(program_name(program).is_some());
        let mut h = 2166136261u32;
        for x in a {
            h = (h ^ x as u32).wrapping_mul(16777619);
        }
        assert!(!hashes.contains(&h), "duplicate program {program}");
        hashes.push(h);
    }
    let mut hashes = Vec::new();
    for key in 35..=81 {
        s.reset();
        s.message(on(9, key), &mut bank());
        s.render(&mut a, PCM);
        assert!(a.iter().any(|&x| x != 0), "drum {key}");
        assert!(drum_name(key).is_some());
        let mut h = 2166136261u32;
        for x in a {
            h = (h ^ x as u32).wrapping_mul(16777619);
        }
        assert!(!hashes.contains(&h), "duplicate drum {key}");
        hashes.push(h);
    }
}
#[test]
fn channels_pedals_bend_and_stealing() {
    let mut s = GmSynth::<24>::new(16000).unwrap();
    for i in 0..24 {
        s.message(on(i % 16, 45 + i), &mut bank());
    }
    assert_eq!(s.active_voices(), 24);
    assert_eq!(s.stolen_voices(), 0);
    s.message(on(0, 90), &mut bank());
    assert_eq!(s.stolen_voices(), 1);
    s.reset();
    s.message(Message::Program {
        channel: 3,
        program: 16,
    }, &mut bank());
    s.message(on(3, 60), &mut bank());
    s.message(cc(3, 64, 127), &mut bank());
    s.render(&mut [0; 1024], PCM);
    s.message(off(3, 60), &mut bank());
    s.render(&mut [0; 4096], PCM);
    assert_eq!(s.active_voices(), 1);
    s.message(cc(3, 64, 0), &mut bank());
    s.render(&mut [0; 8192], PCM);
    assert_eq!(s.active_voices(), 0);
    s.message(cc(3, 101, 0), &mut bank());
    s.message(cc(3, 100, 0), &mut bank());
    s.message(cc(3, 6, 12), &mut bank());
    s.message(Message::Bend {
        channel: 3,
        value: 16383,
    }, &mut bank());
    assert_eq!(s.channel(3).unwrap().bend_semitones, 12);
    s.message(cc(3, 121, 0), &mut bank());
    assert_eq!(s.channel(3).unwrap().bend, 8192);
    assert_eq!(s.channel(3).unwrap().program, 16);
    s.message(on(3, 60), &mut bank());
    s.message(cc(3, 120, 0), &mut bank());
    assert_eq!(s.active_voices(), 0);
}
#[test]
fn stereo_pan_and_mono_volume() {
    let mut s = GmSynth::<8>::new(16000).unwrap();
    s.message(cc(0, 10, 0), &mut bank());
    s.message(on(0, 60), &mut bank());
    let mut b = [[0; 2]; 1000];
    s.render_stereo(&mut b, PCM);
    assert!(b.iter().all(|x| x[1] == 0));
    assert!(b.iter().any(|x| x[0] != 0));
    s.message(cc(0, 7, 0), &mut bank());
    let mut a = [1; 1000];
    s.render(&mut a, PCM);
    assert!(a.iter().all(|&x| x == 0));
}
#[test]
fn chunk_invariant_and_rewind() {
    let f = smf(0, 480, &[&NOTE]);
    let mut p = SmfPlayer::<_, 1, 8>::new(SliceSource(&f), 16000, 0).unwrap();
    let n = p.duration_samples() as usize;
    let mut a = vec![0; n];
    let mut b = vec![0; n];
    p.render(&mut a, &mut bank()).unwrap();
    assert!(p.finished());
    p.reset().unwrap();
    for c in b.chunks_mut(117) {
        p.render(c, &mut bank()).unwrap();
    }
    assert_eq!(a, b);
    assert!(a.iter().any(|&x| x != 0));
    assert_eq!(*a.last().unwrap(), 0);
}
#[test]
fn live_running_status_and_universal_messages() {
    let mut d = LiveDecoder::new();
    let bytes = [
        0x90, 60, 0xf8, 100, 61, 0, 0xc2, 10, 11, 0xf0, 0x7e, 0x7f, 9, 1, 0xf7,
    ];
    let m: Vec<_> = bytes.into_iter().filter_map(|x| d.push(x)).collect();
    assert_eq!(
        m,
        [
            Message::NoteOn {
                channel: 0,
                key: 60,
                velocity: 100
            },
            off(0, 61),
            Message::Program {
                channel: 2,
                program: 10
            },
            Message::Program {
                channel: 2,
                program: 11
            },
            Message::GmReset
        ]
    );
}
#[test]
fn sysex_master_volume_and_skip_meta() {
    let t = [
        0, 255, 1, 3, 65, 66, 67, 0, 240, 7, 127, 127, 4, 1, 0, 64, 247, 0, 240, 5, 126, 127, 9, 1,
        247, 0, 255, 47, 0,
    ];
    let f = smf(0, 480, &[&t]);
    let mut s = Smf::<_, 1>::new(SliceSource(&f), 16000, 0).unwrap();
    assert_eq!(s.next_event().unwrap().unwrap().message, Message::Other);
    assert_eq!(
        s.next_event().unwrap().unwrap().message,
        Message::MasterVolume(8192)
    );
    assert_eq!(s.next_event().unwrap().unwrap().message, Message::GmReset);
}
#[test]
fn fuzz_small_malformed_inputs() {
    let mut seed = 42u32;
    for size in 0..128 {
        for _ in 0..32 {
            let mut b = vec![0; size];
            for x in &mut b {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                *x = (seed >> 24) as u8;
            }
            if let Ok(mut s) = Smf::<_, 4>::new(SliceSource(&b), 16000, 0) {
                let _ = s.duration();
            }
        }
    }
}
#[test]
fn fragmented_smfile_sysex() {
    let t = [0, 240, 2, 126, 127, 0, 247, 3, 9, 1, 247, 0, 255, 47, 0];
    let f = smf(0, 480, &[&t]);
    let mut s = Smf::<_, 1>::new(SliceSource(&f), 16000, 0).unwrap();
    assert_eq!(s.next_event().unwrap().unwrap().message, Message::Other);
    assert_eq!(s.next_event().unwrap().unwrap().message, Message::GmReset);
}
#[test]
fn source_io_error() {
    struct Flash<'a> {
        b: &'a [u8],
        fault: usize,
    }
    impl MidiSource for Flash<'_> {
        fn len(&self) -> usize {
            self.b.len()
        }
        fn byte(&self, i: usize) -> Result<u8, MidiError> {
            if i == self.fault {
                Err(MidiError::Io)
            } else {
                self.b.get(i).copied().ok_or(MidiError::Truncated)
            }
        }
    }
    let f = smf(0, 480, &[&NOTE]);
    assert!(matches!(
        SmfPlayer::<_, 2, 8>::new(Flash { b: &f, fault: 24 }, 16000, 0),
        Err(MidiError::Io)
    ));
}

#[test]
fn timbre_bank_across_rates_registers_and_velocities() {
    for rate in [8000, 16000, 48000] {
        let mut synth = GmSynth::<8>::new(rate).unwrap();
        let mut samples = [0i16; 2048];
        for program in 0..128u8 {
            for (key, velocity) in [(36, 52), (60, 127), (84, 90)] {
                synth.reset();
                synth.message(Message::Program {
                    channel: 0,
                    program,
                }, &mut bank());
                synth.message(Message::NoteOn {
                    channel: 0,
                    key,
                    velocity,
                }, &mut bank());
                synth.render(&mut samples, PCM);
                assert!(
                    samples.iter().any(|&x| x != 0),
                    "program={program}, rate={rate}, key={key}"
                );
                synth.message(Message::Bend {
                    channel: 0,
                    value: 16383,
                }, &mut bank());
                synth.render(&mut samples, PCM);
            }
        }
    }
}

#[test]
fn block_boundaries_and_fade_match_single_frame_rendering() {
    let f = include_bytes!("demo.mid");
    for volume in [0, 37, 85, 100] {
        let mut p = SmfPlayer::<_, 16, 8>::new(SliceSource(f), 8000, 0).unwrap();
        let n = p.duration_samples() as usize;
        p.set_volume(volume);
        let mut a = vec![[0i16; 2]; n];
        assert_eq!(p.render_stereo(&mut a, &mut bank()).unwrap(), n);
        p.reset().unwrap();
        let mut b = vec![[0i16; 2]; n];
        for frame in &mut b {
            assert_eq!(p.render_stereo(core::slice::from_mut(frame), &mut bank()).unwrap(), 1);
        }
        assert_eq!(a, b);
        let mut excess = [[1i16; 2]; 17];
        assert_eq!(p.render_stereo(&mut excess, &mut bank()).unwrap(), 0);
        assert_eq!(excess, [[0i16; 2]; 17]);
    }
}
