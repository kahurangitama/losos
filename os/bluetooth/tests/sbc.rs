use sc_bluetooth::avdtp::Codec;
use sc_bluetooth::sbc::{allocate, coefficient, Encoder, SAMPLES};
use std::f64::consts::PI;

/// A floating point decoder written from the synthesis side of the specification.
struct Decoder {
    v: [Vec<f64>; 2],
}

impl Decoder {
    fn frame(&mut self, f: &[u8]) -> Vec<[f64; 2]> {
        let mut scale = [[0u8; 8]; 2];
        for i in 0..16 {
            scale[i / 8][i % 8] = f[4 + i / 2] >> (4 * (1 - i % 2)) & 15;
        }
        let bits = allocate(&scale, f[2]);
        let mut at = 96;
        let mut take = |n: u8| (0..n).fold(0u32, |v, _| { at += 1; v << 1 | (f[(at - 1) / 8] >> (7 - (at - 1) % 8) & 1) as u32 });
        let mut out = vec![[0.0; 2]; SAMPLES];
        for block in 0..16 {
            for ch in 0..2 {
                let mut s = [0.0; 8];
                for sb in 0..8 {
                    if bits[ch][sb] > 0 {
                        let levels = ((1u32 << bits[ch][sb]) - 1) as f64;
                        s[sb] = 2f64.powi(scale[ch][sb] as i32 + 1) * ((2.0 * take(bits[ch][sb]) as f64 + 1.0) / levels - 1.0);
                    }
                }
                let v = &mut self.v[ch];
                v.rotate_right(16);
                for k in 0..16 {
                    v[k] = (0..8).map(|i| ((i as f64 + 0.5) * (k as f64 + 4.0) * PI / 8.0).cos() * s[i]).sum();
                }
                for j in 0..8 {
                    out[block * 8 + j][ch] = (0..5)
                        .map(|i| -8.0 * (v[i * 32 + j] * coefficient(i * 16 + j) + v[i * 32 + 24 + j] * coefficient(i * 16 + 8 + j)))
                        .sum();
                }
            }
        }
        out
    }
}

/// Signal to noise in dB per channel after a round trip, at the best delay.
fn quality(codec: Codec, wave: impl Fn(usize) -> [f64; 2]) -> [f64; 2] {
    let mut enc = Encoder::new(codec);
    let mut dec = Decoder { v: [vec![0.0; 160], vec![0.0; 160]] };
    let (mut input, mut output) = (vec![], vec![]);
    for n in 0..40 {
        let mut pcm = [0i16; 2 * SAMPLES];
        for i in 0..SAMPLES {
            let w = wave(n * SAMPLES + i);
            pcm[2 * i] = w[0] as i16;
            pcm[2 * i + 1] = w[1] as i16;
            input.push([pcm[2 * i] as f64, pcm[2 * i + 1] as f64]);
        }
        let mut f = [0u8; 256];
        assert_eq!(enc.frame(&pcm, &mut f), codec.frame_len());
        output.extend(dec.frame(&f[..codec.frame_len()]));
    }
    [0, 1].map(|ch| {
        (60..90)
            .map(|d| {
                let (mut s, mut e) = (0.0, 1e-9);
                for i in 1000..input.len() {
                    let x: f64 = input[i - d][ch];
                    s += x * x;
                    e += (x - output[i][ch]).powi(2);
                }
                10.0 * (s / e).log10()
            })
            .fold(f64::MIN, f64::max)
    })
}

#[test]
fn tones_survive_a_round_trip() {
    let tone = |hz: f64, amp: f64, rate: f64| move |i: usize| amp * (2.0 * PI * hz * i as f64 / rate).sin();
    for hz in [44100, 48000] {
        for bitpool in [35, 53] {
            let (l, r) = (tone(440.0, 12000.0, hz as f64), tone(3100.0, 9000.0, hz as f64));
            let q = quality(Codec { hz, bitpool }, |i| [l(i), r(i)]);
            println!("{hz} {bitpool}: {q:?}");
            assert!(q[0] > 40.0 && q[1] > 40.0, "{hz} {bitpool}: {q:?}");
        }
    }
}

#[test]
fn full_scale_and_silence_do_not_break_the_frame() {
    let codec = Codec { hz: 44100, bitpool: 53 };
    let q = quality(codec, |i| if i / 50 % 2 == 0 { [32767.0, -32768.0] } else { [-32768.0, 32767.0] });
    assert!(q[0] > 10.0 && q[1] > 10.0, "{q:?}");
    let mut f = [0u8; 118];
    assert_eq!(Encoder::new(codec).frame(&[0; 256], &mut f), 118);
    assert_eq!(f[4..12], [0; 8]);
}

#[test]
fn allocation_never_exceeds_the_pool() {
    let mut seed = 1u32;
    for _ in 0..20000 {
        let mut scale = [[0u8; 8]; 2];
        for s in scale.iter_mut().flatten() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *s = (seed >> 28) as u8;
        }
        let pool = 2 + (seed >> 8) as u8 % 52;
        let bits = allocate(&scale, pool);
        assert!(bits.iter().flatten().map(|&b| b as u32).sum::<u32>() <= pool as u32);
    }
}
