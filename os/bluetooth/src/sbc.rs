//! SBC encoder, integer only: 16 blocks, 8 subbands, plain stereo, loudness allocation (the one setup `avdtp` configures).
use crate::avdtp::{crc, Codec};

/// Samples per channel in one frame.
pub const SAMPLES: usize = 128;
const HISTORY: usize = 72;

/// First half of the prototype filter of the A2DP specification; the rest mirrors it (`coefficient`).
const PROTO: [f64; 41] = [
    0.0, 1.56575398e-04, 3.43256425e-04, 5.54620202e-04, 8.23919506e-04, 1.13992507e-03, 1.47640169e-03, 1.78371725e-03,
    2.01182542e-03, 2.10371989e-03, 1.99454554e-03, 1.61656283e-03, 9.02154502e-04, -1.78805361e-04, -1.64973098e-03, -3.49717454e-03,
    5.65949473e-03, 8.02941163e-03, 1.04584443e-02, 1.27472335e-02, 1.46525263e-02, 1.59045603e-02, 1.62208471e-02, 1.53184106e-02,
    1.29371806e-02, 8.85757540e-03, 2.92408442e-03, -4.91578024e-03, -1.46404076e-02, -2.61098752e-02, -3.90751381e-02, -5.31873032e-02,
    6.79989431e-02, 8.29847578e-02, 9.75753918e-02, 1.11196689e-01, 1.23264548e-01, 1.33264415e-01, 1.40753505e-01, 1.45389847e-01,
    1.46955068e-01,
];

pub const fn coefficient(i: usize) -> f64 {
    match i {
        0..=40 => PROTO[i],
        48 | 64 => -PROTO[80 - i],
        _ => PROTO[80 - i],
    }
}

/// The filter times 2^17.
const FILTER: [i16; 80] = {
    let mut t = [0; 80];
    let mut i = 0;
    while i < 80 {
        let v = coefficient(i) * 131072.0;
        t[i] = (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i16;
        i += 1;
    }
    t
};

/// cos((2 * band + 1) * n * pi / 16) times 2^15.
const COS: [[i32; 8]; 8] = {
    const QUARTER: [i32; 9] = [32768, 32138, 30274, 27246, 23170, 18205, 12540, 6393, 0];
    let mut t = [[0; 8]; 8];
    let mut i = 0;
    while i < 64 {
        let a = (2 * (i / 8) + 1) * (i % 8) % 32;
        let a = if a > 16 { 32 - a } else { a };
        t[i / 8][i % 8] = if a > 8 { -QUARTER[16 - a] } else { QUARTER[a] };
        i += 1;
    }
    t
};

/// Bits per sample of each subband, from the scale factors of both channels.
pub fn allocate(scale: &[[u8; 8]; 2], bitpool: u8) -> [[u8; 8]; 2] {
    // The same for 44.1 and 48 kHz.
    const OFFSET: [i32; 8] = [-4, 0, 0, 0, 0, 0, 1, 2];
    let pool = bitpool as i32;
    let mut need = [[0i32; 8]; 2];
    let mut top = i32::MIN;
    for (ch, row) in need.iter_mut().enumerate() {
        for (sb, n) in row.iter_mut().enumerate() {
            let loud = scale[ch][sb] as i32 - OFFSET[sb];
            *n = if scale[ch][sb] == 0 { -5 } else if loud > 0 { loud / 2 } else { loud };
            top = top.max(*n);
        }
    }
    let (mut count, mut slice, mut level) = (0, 0, top + 1);
    loop {
        level -= 1;
        count += slice;
        slice = 0;
        for &n in need.iter().flatten() {
            if n == level + 1 {
                slice += 2;
            } else if n > level + 1 && n < level + 16 {
                slice += 1;
            }
        }
        if count + slice >= pool {
            break;
        }
    }
    if count + slice == pool {
        count += slice;
        level -= 1;
    }
    let mut bits = [[0u8; 8]; 2];
    for i in 0..16 {
        let n = need[i / 8][i % 8];
        bits[i / 8][i % 8] = if n < level + 2 { 0 } else { (n - level).min(16) as u8 };
    }
    for i in 0..16 {
        let (ch, sb) = (i % 2, i / 2);
        if count >= pool {
            break;
        }
        let b = &mut bits[ch][sb];
        if (2..16).contains(b) {
            *b += 1;
            count += 1;
        } else if need[ch][sb] == level + 1 && pool > count + 1 {
            *b = 2;
            count += 2;
        }
    }
    for i in 0..16 {
        let b = &mut bits[i % 2][i / 2];
        if count < pool && *b < 16 {
            *b += 1;
            count += 1;
        }
    }
    bits
}

pub struct Encoder {
    codec: Codec,
    /// Per channel: the tail of the last frame, then the new samples.
    line: [[i16; HISTORY + SAMPLES]; 2],
}

impl Encoder {
    pub fn new(codec: Codec) -> Self {
        Encoder { codec, line: [[0; HISTORY + SAMPLES]; 2] }
    }

    /// Encode interleaved stereo into `out`, which holds at least `Codec::frame_len` bytes; returns that length.
    pub fn frame(&mut self, pcm: &[i16; 2 * SAMPLES], out: &mut [u8]) -> usize {
        // Subband samples times 256.
        let mut bands = [[[0i32; 8]; 16]; 2];
        let mut scale = [[0u8; 8]; 2];
        for ch in 0..2 {
            let line = &mut self.line[ch];
            line.copy_within(SAMPLES.., 0);
            let peak = split(pcm, ch, line, &mut bands[ch]);
            for (s, p) in scale[ch].iter_mut().zip(peak) {
                // The smallest value with peak < 2^(value + 1).
                *s = (32 - (p >> 9).leading_zeros()).min(15) as u8;
            }
        }
        let bits = allocate(&scale, self.codec.bitpool);
        let len = self.codec.frame_len();
        let out = &mut out[..len];
        out.fill(0);
        out[..3].copy_from_slice(&[0x9c, if self.codec.hz == 44100 { 0xb9 } else { 0xf9 }, self.codec.bitpool]);
        for i in 0..8 {
            out[4 + i] = scale[i / 4][i % 4 * 2] << 4 | scale[i / 4][i % 4 * 2 + 1];
        }
        out[3] = crc(out);
        pack(&bands, &scale, &bits, &mut out[12..]);
        len
    }
}

// The hot loops are ARM code: Thumb on this core has no 64-bit multiply. Iterators and closures would stay
// Thumb functions, called for every sample, so these are plain loops.

/// Take one channel's new samples into `line` and split it into subbands; returns the peak of each.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn split(pcm: &[i16; 2 * SAMPLES], ch: usize, line: &mut [i16; HISTORY + SAMPLES], bands: &mut [[i32; 8]; 16]) -> [u32; 8] {
    let mut i = 0;
    while i < SAMPLES {
        line[HISTORY + i] = pcm[(2 * i + ch) & (2 * SAMPLES - 1)];
        i += 1;
    }
    let mut peak = [0u32; 8];
    let mut block = 0;
    while block < 16 {
        // The newest of this block's 80 samples; the filter runs back in time.
        let new = block * 8 + 79;
        let mut y = [0i32; 16];
        let mut i = 0;
        while i < 16 {
            let at = new - i;
            y[i] = (FILTER[i] as i32 * line[at] as i32
                + FILTER[i + 16] as i32 * line[at - 16] as i32
                + FILTER[i + 32] as i32 * line[at - 32] as i32
                + FILTER[i + 48] as i32 * line[at - 48] as i32
                + FILTER[i + 64] as i32 * line[at - 64] as i32)
                >> 9;
            i += 1;
        }
        // The cosine matrix is symmetric around input 4 and antisymmetric around input 12.
        let t = [y[4], y[3] + y[5], y[2] + y[6], y[1] + y[7], y[0] + y[8], y[9] - y[15], y[10] - y[14], y[11] - y[13]];
        let mut sb = 0;
        while sb < 8 {
            let c = &COS[sb];
            let sum = t[0] as i64 * c[0] as i64
                + t[1] as i64 * c[1] as i64
                + t[2] as i64 * c[2] as i64
                + t[3] as i64 * c[3] as i64
                + t[4] as i64 * c[4] as i64
                + t[5] as i64 * c[5] as i64
                + t[6] as i64 * c[6] as i64
                + t[7] as i64 * c[7] as i64;
            let v = (sum >> 15) as i32;
            bands[block][sb] = v;
            let size = if v < 0 { -v } else { v } as u32;
            if size > peak[sb] {
                peak[sb] = size;
            }
            sb += 1;
        }
        block += 1;
    }
    peak
}

/// Quantise the subband samples and write them as one bit stream.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn pack(bands: &[[[i32; 8]; 16]; 2], scale: &[[u8; 8]; 2], bits: &[[u8; 8]; 2], out: &mut [u8]) {
    let (mut at, mut hold, mut held) = (0, 0u32, 0u32);
    let mut i = 0;
    while i < 256 {
        let (block, ch, sb) = (i / 16, i / 8 % 2, i % 8);
        i += 1;
        let b = bits[ch][sb] as u32;
        if b == 0 {
            continue;
        }
        let shift = scale[ch][sb] as u32 + 9;
        let levels = (1u32 << b) - 1;
        // Never negative: the sample is below 2^shift.
        let mut q = (((bands[ch][block][sb] + (1 << shift)) as u32 as u64 * levels as u64) >> (shift + 1)) as u32;
        if q >= levels {
            q = levels - 1;
        }
        hold = hold << b | q;
        held += b;
        while held >= 8 {
            held -= 8;
            if at < out.len() {
                out[at] = (hold >> held) as u8;
            }
            at += 1;
        }
    }
    if held > 0 && at < out.len() {
        out[at] = (hold << (8 - held)) as u8;
    }
}
