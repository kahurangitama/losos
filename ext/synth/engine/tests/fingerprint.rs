//! The sound is, bit for bit, the one of the original project: the sum is from its docs/OPTIMIZATION.md.
#![allow(clippy::all)]
use losos_audio::midi::{GmSynth, Message, SmfPlayer, SliceSource, Whole};
/// The samples as the package carries them.
static PCM: &[u8] = include_bytes!("../../samples.pcm");
fn bank() -> Whole<'static> {
    Whole(PCM)
}
fn hash(h: &mut u64, sample: i16) {
    for byte in sample.to_le_bytes() { *h = (*h ^ u64::from(byte)).wrapping_mul(1099511628211); }
}
fn control(s: &mut GmSynth<8>, cc: u8, value: u8) {
    s.message(Message::Control {channel:0,controller:cc,value}, &mut bank());
}
#[test]
fn sounds_like_the_original() {
    let mut h=14695981039346656037u64;
    let mut mono=[0i16; 1024];
    let mut stereo=[[0i16;2]; 512];
    for rate in [8000,16000,22050,44100,48000] {
        let mut synth=GmSynth::<8>::new(rate).unwrap();
        for program in 0..128 {
            for key in [24,36,48,60,72,84,96,108] {
                for velocity in [40,100,127] {
                    synth.reset();
                    synth.message(Message::Program {channel:0, program}, &mut bank());
                    synth.message(Message::NoteOn {channel:0,key,velocity}, &mut bank());
                    synth.render(&mut mono, PCM); for x in mono {hash(&mut h,x)}
                    control(&mut synth,1,73); control(&mut synth,10,101);
                    synth.message(Message::Bend {channel:0,value:11200}, &mut bank());
                    synth.render_stereo(&mut stereo, PCM); for [l,r] in stereo {hash(&mut h,l);hash(&mut h,r)}
                    control(&mut synth,64,127);
                    synth.message(Message::NoteOff {channel:0,key,velocity:0}, &mut bank());
                    synth.render(&mut mono[..64], PCM); for &x in &mono[..64] {hash(&mut h,x)}
                    control(&mut synth,64,0);
                    synth.render(&mut mono, PCM); for x in mono {hash(&mut h,x)}
                }
            }
        }
        for key in 35..=81 {
            synth.reset(); synth.message(Message::NoteOn {channel:9,key,velocity:100}, &mut bank());
            synth.render(&mut mono, PCM); for x in mono {hash(&mut h,x)}
        }
        let file=include_bytes!("demo.mid");
        for volume in [0,85,100] {
            let mut p=SmfPlayer::<_,16,8>::new(SliceSource(file),rate,0).unwrap();
            p.set_volume(volume);
            while !p.finished() {
                let n=p.render(&mut mono, &mut bank()).unwrap();for &x in &mono[..n] {hash(&mut h,x)}
            }
            p.reset().unwrap();
            while !p.finished() {
                let n=p.render_stereo(&mut stereo, &mut bank()).unwrap();for &[l,r] in &stereo[..n] {hash(&mut h,l);hash(&mut h,r)}
            }
        }
    }
    assert_eq!(h, 0x602b94d228226e43);
}
