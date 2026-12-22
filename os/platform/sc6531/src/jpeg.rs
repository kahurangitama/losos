//! Hardware JPEG decoder: the video block at `0x2021_0000`, which reads and writes memory through the camera block (DCAM,
//! `0x2020_0000`). Nothing of it is in the datasheet; the order and the values here are the stock firmware's picture decode in slices
//! (user.bin 0x081a333c.., docs/JPEG_HW.md). It is polled, no interrupt is used.
use crate::cpu::flush_inval_dcache;
use crate::hw::{millis, rd, wr};
use sc_hal::jpeg::{Job, Sampling, Sink, Source, Strip};

const DCAM: usize = 0x2020_0000;
const VSP: usize = 0x2021_0000;
/// Bitstream reader, variable-length decoder, transform, memory interface.
const BSM: usize = VSP + 0x400;
const VLD: usize = VSP + 0x800;
const DCT: usize = VSP + 0x1000;
const MBIO: usize = VSP + 0x1800;

const VSP_CLOCK: usize = 0x8d20_0040;
const AHB_EB: usize = 0x2050_0080;
const AHB_EB_DCAM: u32 = 2;
const AHB_RST_VSP: u32 = 8;

/// Longest one row of MCUs may take, reading the card included.
const ROW_MS: u32 = 1000;
/// Sizes of one bitstream buffer.
const MIN_BITS: usize = 2048;
const MAX_BITS: usize = 32 * 1024;

/// Which step failed, in the low byte of the error; the decoder's status is above it.
const BAD_INPUT: u32 = 1;
const NO_MEMORY_ACCESS: u32 = 2;
const NO_BITSTREAM: u32 = 3;
const BAD_DATA: u32 = 4;
const TIMEOUT: u32 = 5;

fn wait(ms: u32, mut ready: impl FnMut() -> bool) -> bool {
    let t0 = millis();
    loop {
        if ready() {
            return true;
        }
        if millis().wrapping_sub(t0) > ms {
            return false;
        }
    }
}

/// Write one of the block's table memories, which the CPU reaches only while bit 4 of the configuration is set.
fn load(at: usize, words: &[u32]) -> Result<(), u32> {
    wr(DCAM, 0x19);
    if !wait(20, || rd(DCAM) & 0x80 != 0) {
        return Err(NO_MEMORY_ACCESS);
    }
    for (i, w) in words.iter().enumerate() {
        wr(at + 4 * i, *w);
    }
    wr(DCAM, 9);
    Ok(())
}

/// The two bitstream buffers. The decoder empties them in turn and clears a buffer's ready bit when it is done with it.
struct Bits<'a, 'b> {
    buf: [&'a mut [u8]; 2],
    next: usize,
    source: &'a mut Source<'b>,
}

impl Bits<'_, '_> {
    /// Put the next part of the file into the next buffer.
    fn load(&mut self) {
        let b = &mut *self.buf[self.next];
        // zeroes after the end: without them the reader stops before the last block
        let n = (self.source)(b).min(b.len());
        b[n..].fill(0);
        crate::cpu::clean_dcache(b.as_ptr(), b.len());
        // the decoder moves the address along, so it has to be written every time
        wr(DCAM + 0x50 + 4 * self.next, b.as_ptr() as u32);
        self.next ^= 1;
    }
    fn words(&self) -> u32 {
        self.buf[0].len() as u32 / 4
    }
    /// Fill what is empty. Only while the decoder is paused or starved: it changes the same register.
    fn refill(&mut self) {
        loop {
            let ready = 0x8000_0000 >> self.next;
            if rd(BSM) & ready != 0 {
                break;
            }
            self.load();
            wr(BSM, rd(BSM) & 0xc000_0000 | ready | self.words());
        }
    }
}

fn run(job: &Job, shrink: u8, planes: [&[u8]; 2], bits: &mut Bits, sink: &mut Sink) -> Result<(), u32> {
    let (across, down) = job.mcus();
    let (w, h) = job.padded();
    let (stride, height) = (w >> shrink, h >> shrink);
    let rows = height / down as usize;
    let size = stride * rows;
    let place = |bank: usize| {
        let luma = planes[bank].as_ptr() as u32;
        wr(DCAM + 0x40 + 8 * bank, luma);
        wr(DCAM + 0x44 + 8 * bank, luma + size as u32);
    };

    wr(DCAM, 9);
    wr(DCAM + 0x24, 0);
    place(0);
    place(1);
    bits.load();
    bits.load();
    wr(DCAM + 0x64, 0);
    wr(VSP, 0x102cb);
    wr(DCAM + 0x14, 0xffff);
    wr(DCAM + 0x60, 3);
    // distance between the planes, in words
    wr(DCAM + 0x64, (size as u32) >> 2 << 4);
    wr(DCAM + 0x0c, (height as u32 & 0xfff) << 16 | stride as u32 & 0xfff);
    wr(BSM + 4, 0x8000_0000);
    // the length has to be there before the tables, the ready bits only after them
    wr(BSM, bits.words());
    wr(VLD + 0x7c, across as u32 * down as u32);
    wr(DCT, (job.sampling as u32) << 9 | 0x102);
    wr(DCT + 0x40, 1);
    wr(MBIO, (shrink as u32) << 12 | ((shrink != 0) as u32) << 8 | 2);

    wr(VLD + 0x84, job.lengths[0]);
    wr(VLD + 0x88, job.lengths[1]);
    for (i, w) in job.codes.iter().enumerate() {
        wr(VLD + 0x8c + 4 * i, *w);
    }
    load(DCAM + 0x2000, &job.symbols)?;
    load(DCAM + 0x300, &job.quant)?;

    wr(VSP + 4, (job.sampling as u32) << 24 | (down as u32) << 12 | across as u32);
    wr(BSM, 0xc000_0000 | bits.words());
    if !wait(20, || rd(BSM + 0x18) & 0x8000_0000 != 0) {
        return Err(NO_BITSTREAM);
    }
    for dc in [0x70, 0x74, 0x78] {
        wr(VLD + dc, 0);
    }
    wr(VLD + 0x80, if job.restart == 0 { 0x3ffff } else { job.restart as u32 });

    let halved = job.sampling.chroma_halved();
    let mut show = |row: usize| {
        let (luma, chroma) = planes[row & 1].split_at(size);
        let chroma = if job.sampling == Sampling::Grey { &[] } else { &chroma[..size >> halved as u32] };
        sink(&Strip { y: row * rows, stride, luma, chroma, chroma_halved: halved });
    };
    // one row of MCUs at a time, into the two output buffers in turn: a row is decoded while the CPU works on the one before
    for row in 0..down as usize {
        let bank = row & 1;
        place(bank);
        bits.refill();
        wr(MBIO + 0x10, 1 << bank);
        wr(MBIO + 0x18, 1);
        wr(VLD + 0x7c, across as u32);
        wr(MBIO + 0x0c, across as u32);
        wr(VLD, 1);
        if row > 0 {
            show(row - 1);
        }
        let last = row + 1 == down as usize;
        let mut bad = false;
        let ended = wait(ROW_MS, || {
            bad = rd(VLD) & 1 << 30 != 0;
            // both buffers used up within one row
            if rd(BSM) >> 30 == 0 {
                bits.refill();
            }
            let at = rd(MBIO + 8);
            let written = if last { rd(MBIO + 0x10) & 4 != 0 } else { (at >> 16 & 0x3ff) * across as u32 + (at & 0x3ff) >= (row as u32 + 1) * across as u32 };
            bad || written && rd(DCAM + 0x68) & 1 == 0
        });
        if bad || !ended {
            return Err((row as u32) << 8 | if bad { BAD_DATA } else { TIMEOUT });
        }
        flush_inval_dcache(planes[bank].as_ptr(), planes[bank].len());
    }
    show(down as usize - 1);
    Ok(())
}

/// See `Platform::jpeg_decode`. The camera must be closed.
pub fn decode(job: &Job, shrink: u8, work: &mut [u8], source: &mut Source, sink: &mut Sink) -> Result<(), u32> {
    let (w, h) = job.padded();
    let (across, down) = job.mcus();
    // 4:1:1: how the hardware lays its chroma out has not been seen
    if shrink > 2 || w > 4096 || h > 8192 || across > 0x3ff || down > 0x3ff || job.sampling == Sampling::S411 {
        return Err(BAD_INPUT);
    }
    // two output buffers of one MCU row (chroma can be as big as luma), the rest for two bitstream buffers
    let bank = ((w >> shrink) * (h / down as usize >> shrink) * 2).next_multiple_of(256);
    let skip = work.as_ptr().align_offset(256);
    let room = work.len().saturating_sub(skip) & !255;
    if room < 2 * bank + 2 * MIN_BITS {
        return Err(BAD_INPUT);
    }
    let bits = ((room / 2 - bank) & !255).min(MAX_BITS);
    let (planes, rest) = work[skip..].split_at_mut(2 * bank);
    let (a, rest) = rest.split_at_mut(bits);
    flush_inval_dcache(planes.as_ptr(), planes.len());
    let mut bits = Bits { buf: [a, &mut rest[..bits]], next: 0, source };

    let (clock, enabled) = (rd(VSP_CLOCK), rd(AHB_EB));
    wr(VSP_CLOCK, clock & !7 | 3);
    wr(AHB_EB + 0x1000, AHB_EB_DCAM);
    crate::hw::ahb_reset(AHB_RST_VSP);
    let (one, two) = planes.split_at(bank);
    let result = run(job, shrink, [one, two], &mut bits, sink);
    // stop as the stock does, then leave the clocks as they were
    wr(BSM, rd(BSM) & 0x3fff_ffff);
    wr(MBIO + 0x18, 0);
    wait(20, || rd(DCAM + 0x68) & 1 == 0);
    crate::hw::ahb_reset(AHB_RST_VSP);
    wr(DCAM, 0);
    wr(AHB_EB + 0x2000, !enabled & AHB_EB_DCAM);
    wr(VSP_CLOCK, clock);
    result
}
