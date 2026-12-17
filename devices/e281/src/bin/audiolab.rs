//! Audio bring-up lab for the Ergo E281 (experimental). See docs/AUDIO.md.
//!
//! Live register viewer plus a guarded bit-poke, to find which analog-die bits make the speaker sound.
//! Writes are confined to: the analog-die audio windows (Aud_if / Aud_dig / Aud_ana), the VBC block,
//! and global register 0x8b000044 (ARM takes the VBC). Nothing else can be written from here.
//!
//!   SOFT_L / SOFT_R  previous / next page        UP / DOWN   move register cursor
//!   LEFT / RIGHT     move bit cursor             OK          toggle that bit (writes the register!)
//!   CALL             set arm_vb_acc (0x8b000044 bit 7)
//!   1                un-gate audio: MODULE_EN0.AUD_EN + ARM_CLK_EN0 audio clocks
//!   0                staged test of the stock AUD (0x8a002000) bring-up; reports whether AUD and the VBC answer
//!   STAR             tone: program VBC + fill the DAC buffer (8 kHz, quiet square wave) and start
//!   POUND            stop: clear VBENABLE
//! Every write is shown in the log line at the bottom, so report what you pressed and what you heard.
#![no_std]
#![no_main]

use sc_abi::key::*;
use sc_gfx::{draw_text, fill_rect, rgb};
use sc_hal::{Display, Keypad};
use soc_sc6531e::hw;
use soc_sc6531e::lcd::{set_backlight_percent, LcdcDisplay, Lcm};
use soc_sc6531e::periph::SprdKeypad;

#[path = "../panel.rs"]
mod panel;
#[path = "../dump.rs"]
mod dump;
#[path = "../pinmap.rs"]
mod pinmap;

static mut FRAMEBUF: [u16; 240 * 320] = [0; 240 * 320];

/// Same matrix map as the main firmware (only the keys this tool uses).
static KEYMAP: [u16; 32] = {
    let mut m = [0u16; 32];
    m[0] = CALL;
    m[1] = DIGIT0 + 1;
    m[16] = DIGIT0 + 2;
    m[11] = DIGIT0 + 3;
    m[2] = DIGIT0 + 4;
    m[3] = DIGIT0 + 7;
    m[17] = DIGIT0 + 5;
    m[12] = DIGIT0 + 6;
    m[18] = DIGIT0 + 8;
    m[13] = DIGIT0 + 9;
    m[4] = STAR;
    m[14] = POUND;
    m[19] = DIGIT0;
    m[5] = LEFT;
    m[9] = RIGHT;
    m[7] = UP;
    m[15] = DOWN;
    m[8] = OK;
    m[6] = SOFT_L;
    m[10] = SOFT_R;
    m
};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// 16-bit analog-die register read over ADI.
    Adi,
    /// 32-bit APB register.
    Apb,
}

struct Page {
    name: &'static [u8],
    kind: Kind,
    base: u32,
    count: u32,
    stride: u32,
    /// Writes allowed on this page (global page: only `GLOBAL_ARM_VB`).
    writable: bool,
}

const VBC: u32 = 0x8200_3000;
/// Analog-die global regs (datasheet 13.1.1): MODULE_EN0 bit4 = AUD_EN; ARM_CLK_EN0 bit7 = CLK_AUD_SCLK_EN,
/// bit1 = 6.5M clock, bit0 = CLK_AUDIF.
const MODULE_EN0: u32 = 0x8200_1408;
const ARM_CLK_EN0: u32 = 0x8200_140c;
const APB_EN: u32 = 0x8b00_00a8;
const AHB_EN: u32 = 0x2050_0080;
const GEN_EN: u32 = 0x8b00_0080;
const GLB40: u32 = 0x8b00_0040;
const GLOBAL_ARM_VB: u32 = 0x8b00_0044;

static PAGES: [Page; 15] = [
    Page { name: b"ana global 1400", kind: Kind::Adi, base: 0x8200_1400, count: 12, stride: 4, writable: true },
    Page { name: b"Aud_dig 1280", kind: Kind::Adi, base: 0x8200_1280, count: 32, stride: 4, writable: true },
    Page { name: b"Aud_ana 1380", kind: Kind::Adi, base: 0x8200_1380, count: 32, stride: 4, writable: true },
    Page { name: b"Aud_if  10c0", kind: Kind::Adi, base: 0x8200_10c0, count: 16, stride: 4, writable: true },
    Page { name: b"VBC 82003000", kind: Kind::Apb, base: VBC, count: 18, stride: 4, writable: true },
    Page { name: b"VBC fifo 820031c0", kind: Kind::Apb, base: VBC + 0x1c0, count: 6, stride: 4, writable: true },
    Page { name: b"APB en 8b0000a0", kind: Kind::Apb, base: 0x8b00_00a0, count: 4, stride: 4, writable: true },
    Page { name: b"GEN 8b000080", kind: Kind::Apb, base: 0x8b00_0080, count: 4, stride: 4, writable: true },
    Page { name: b"AHB en 20500080", kind: Kind::Apb, base: 0x2050_0080, count: 2, stride: 4, writable: true },
    // Read-only views of the ARM<->DSP mailboxes the stock firmware uses (writes are refused by `allowed`).
    Page { name: b"shared 30000000", kind: Kind::Apb, base: 0x3000_0000, count: 24, stride: 4, writable: false },
    Page { name: b"clkgen 8d200000", kind: Kind::Apb, base: 0x8d20_0000, count: 16, stride: 4, writable: false },
    Page { name: b"dsp cmd 40014000", kind: Kind::Apb, base: 0x4001_4000, count: 24, stride: 4, writable: false },
    Page { name: b"dsp pcm 40019000", kind: Kind::Apb, base: 0x4001_9000, count: 24, stride: 4, writable: false },
    Page { name: b"dsp pcm 4001a000", kind: Kind::Apb, base: 0x4001_a000, count: 24, stride: 4, writable: false },
    Page { name: b"global 8b000040", kind: Kind::Apb, base: 0x8b00_0040, count: 8, stride: 4, writable: true },
];

fn read(p: &Page, i: u32) -> u32 {
    let a = p.base + i * p.stride;
    match p.kind {
        Kind::Adi => hw::adi_read(a),
        Kind::Apb => hw::rd(a as usize),
    }
}

/// Write is allowed only inside the audio windows (enforced here, not just by the UI).
fn allowed(a: u32) -> bool {
    matches!(a, 0x8200_10c0..=0x8200_10ff | 0x8200_1280..=0x8200_12ff | 0x8200_1380..=0x8200_13ff | 0x8200_3000..=0x8200_30ff | MODULE_EN0 | ARM_CLK_EN0)
        || a == GLOBAL_ARM_VB
}

fn write(kind: Kind, a: u32, v: u32) -> bool {
    if !allowed(a) {
        return false;
    }
    match kind {
        Kind::Adi => hw::adi_write(a, v),
        Kind::Apb => hw::wr(a as usize, v),
    }
    true
}

fn hex(v: u32, digits: usize, out: &mut [u8]) {
    for i in 0..digits {
        out[i] = b"0123456789abcdef"[(v >> ((digits - 1 - i) * 4) & 0xf) as usize];
    }
}

/// VBC tone: 8 kHz square wave, 160-sample halves (documented registers only). The buffer-write
/// mechanism (sequential writes to VBDA0 with RAMSW_EN) is a datasheet reading, not verified.
fn tone_start() {
    // arm_vb_acc (bit 7) + DAC clocks vb_da0on/vb_da1on (bits 4:3; the datasheet also says 5:4, so set 5 too)
    hw::set(GLOBAL_ARM_VB as usize, 1 << 7 | 1 << 5 | 1 << 4 | 1 << 3);
    hw::wr((VBC + 0x10) as usize, 159 << 8); // VBBUFFSIZE: DA size 160
    hw::wr((VBC + 0x34) as usize, 2 << 2 | 2); // VBINTTYPE: software-cleared
    hw::wr((VBC + 0x18) as usize, 1 << 10); // RAMSW_EN, buffer 0, VBENABLE still low
    for b in 0..2u32 {
        hw::wr((VBC + 0x18) as usize, 1 << 10 | b << 9);
        for n in 0..160u32 {
            let s: i16 = if (n / 8) & 1 == 0 { 3000 } else { -3000 }; // 500 Hz
            hw::wr(VBC as usize, s as u16 as u32);
        }
    }
    hw::wr((VBC + 0x18) as usize, 1 << 15 | 1 << 13); // VBENABLE + VBDA0DMA_EN
}

/// Apply the clock enables the STOCK firmware had when it opened its codec (captured by `audiohook`):
/// APB_EN 0xd7ebcfde, AHB_EN 0x0009d3d5, ana MODULE_EN0 0xbf, ARM_CLK_EN0 0x65. Set-only (through the +0x1000
/// aliases / OR), nothing is cleared. Returns the VBC fifo canary and a VBC write/readback after each step.
fn vendor_clocks() -> [(u32, u32); 3] {
    let probe = || {
        let c = hw::rd((VBC + 0x1c0) as usize);
        hw::wr((VBC + 0x10) as usize, 159 << 8);
        (c, hw::rd((VBC + 0x10) as usize))
    };
    let mut r = [(0, 0); 3];
    hw::wr((APB_EN + 0x1000) as usize, 0xd7eb_cfde);
    r[0] = probe();
    hw::wr((AHB_EN + 0x1000) as usize, 0x0009_d3d5);
    r[1] = probe();
    hw::adi_write_or(MODULE_EN0, 0xbf);
    hw::adi_write_or(ARM_CLK_EN0, 0x65);
    r[2] = probe();
    r
}

/// Registers where the STOCK firmware's state (captured by `audiohook` at its codec open) differs from ours,
/// least invasive first. Each is written with the stock value, one at a time.
static STOCK_REGS: [(u32, u32); 14] = [
    (0x2050_00d8, 0xffff_ffff),
    (0x2050_00c4, 0x0818_1828),
    (0x2050_00b4, 0x3808_0808),
    (0x8d20_0038, 0x102),
    (0x8d20_0040, 0x3),
    (0x8d20_0044, 0x2),
    (0x8d20_0060, 0x1),
    (0x8b00_0120, 0x76),
    (0x8b00_01a0, 0x0002_a800),
    (0x8b00_0020, 0x1f00_07f1),
    (0x8b00_0000, 0x0010_0020),
    (0x2050_00ac, 0x0007_0000),
    (0x8d20_0054, 0x5),
    (0x8d20_0058, 0x6),
];

/// Apply STOCK_REGS one by one. The register about to be written is drawn BEFORE the write, so on a hang the
/// last line names the culprit. Returns the index of the first write after which the VBC answers.
fn stock_regs<D: Display>(d: &mut D) -> Option<usize> {
    let (bg, fg, hi) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(255, 200, 0));
    for (i, &(a, v)) in STOCK_REGS.iter().enumerate() {
        let mut b = [b' '; 30];
        b[..6].copy_from_slice(b"write ");
        hex(a, 8, &mut b[6..]);
        b[15] = b'=';
        hex(v, 8, &mut b[16..]);
        fill_rect(d, 0, 200, 240, 10, bg);
        draw_text(d, 0, 200, &b, hi, bg);
        d.flush();
        hw::delay_ms(300);
        hw::wr(a as usize, v);
        hw::delay_ms(30);
        let c = hw::rd((VBC + 0x1c0) as usize);
        hw::wr((VBC + 0x10) as usize, 159 << 8);
        let r = hw::rd((VBC + 0x10) as usize);
        if c != 0 || r != 0 {
            let mut o = [b' '; 30];
            o[..6].copy_from_slice(b"ALIVE ");
            hex(a, 8, &mut o[6..]);
            hex(c, 4, &mut o[15..]);
            hex(r, 4, &mut o[20..]);
            fill_rect(d, 0, 212, 240, 10, bg);
            draw_text(d, 0, 212, &o, fg, bg);
            d.flush();
            return Some(i);
        }
    }
    None
}

/// VBC through the AHB/DSP-matrix window (datasheet 6.7.5.1: half-word access only). Probes a few registers and a
/// write/readback of VBBUFFSIZE (+0x10). Returns [0x10, 0x14, 0x18, 0x1c0 before, 0x10 after write].
fn ahb_probe() -> [u32; 5] {
    let h = |off: u32| unsafe { core::ptr::read_volatile((0x1063_0000 + off) as *const u16) as u32 };
    let before = [h(0x10), h(0x14), h(0x18), h(0x1c0)];
    unsafe { core::ptr::write_volatile((0x1063_0000 + 0x10) as *mut u16, 159 << 8) };
    [before[0], before[1], before[2], before[3], h(0x10)]
}

/// The digital codec block `AUD` (datasheet 11.5), between the VBC FIFOs and the analog codec.
const AUD: u32 = 0x8a00_2000;

fn aud_rmw(off: u32, keep: u32, or: u32) {
    let a = (AUD + off) as usize;
    hw::wr(a, (hw::rd(a) & keep) | or);
}

/// vendor 0x33cf2: pulse the AUD soft reset (digital, set/clear aliases of 0x8b000068 bit 21) together with the
/// audio-interface soft reset on the analog die (SOFT_RST0 bit 6).
fn stock_aud_reset() {
    const SOFT_RST0: u32 = 0x8200_1414;
    hw::wr(0x8b00_1068, 1 << 21);
    hw::adi_write_or(SOFT_RST0, 1 << 6);
    hw::delay_ms(2);
    hw::wr(0x8b00_2068, 1 << 21);
    hw::adi_write_clr(SOFT_RST0, 1 << 6);
    hw::delay_ms(5);
}

/// VBC/AUD ownership and enables. On this chip the VBC bits the datasheet puts in 0x8b000044 live here:
/// bit 2 = VBC on, bits 6/5 = DAC0/DAC1 clocks, bit 8 = ARM owns the VBC (must stay set: with it clear, VBC registers
/// read 0 and writes, including VBENABLE, are dropped). Bits 10:9 gate AUD.
const AUDIO_CTL: usize = 0x8b00_01c4;

/// vendor 0x8cfc2 without the buffer clear: VBC clock source, clock enable, VBC on.
fn stock_vbc_on() {
    let (src, div) = (0x8d20_00b8, 0x8d20_00bc);
    hw::wr(src, (hw::rd(src) & !3) | 2);
    hw::wr(div, (hw::rd(div) & !7) | 2);
    hw::set(0x8b00_02d8, 1 << 18);
    hw::set(AUDIO_CTL, 4);
    hw::delay_ms(2);
}

/// Stop the VBC, fill both ping-pong buffers of both channels with a square wave (vendor 0x8cf5c, which fills
/// them with silence), and start it again. `period` must divide 160 so the two buffers loop seamlessly.
fn vbc_square(period: u32, amp: i16) {
    hw::set(AUDIO_CTL, 0x100 | 0x60);
    hw::wr((VBC + 0x18) as usize, 0);
    hw::wr((VBC + 0x18) as usize, 1 << 10);
    hw::wr((VBC + 0x10) as usize, 159 << 8);
    for buf in [1u32, 0] {
        hw::wr((VBC + 0x18) as usize, 1 << 10 | buf << 9);
        for n in 0..160 {
            let s = if n % period < period / 2 { amp } else { -amp } as u16 as u32;
            hw::wr(VBC as usize, s);
            hw::wr((VBC + 4) as usize, s);
        }
    }
    hw::wr((VBC + 0x18) as usize, 0);
    hw::wr((VBC + 0x10) as usize, 159 << 8 | 159);
    hw::wr((VBC + 0x18) as usize, 1 << 15); // VBENABLE
}

/// VBC DAC output stage: filter and digital gain bypassed, 24-bit output (DAHPCTL bit 8; it resets to 16-bit, while
/// AUD's IIS input resets to 24-bit and stock plays with it set).
fn vbc_output() {
    hw::wr((VBC + 0x44) as usize, 0x1818);
    hw::wr((VBC + 0x48) as usize, 0x017f);
}

/// Speaker power amplifier. Stock has two enables and picks one by an ADC reading at boot (vendor 0x486f6):
/// A is its state 3 (vendor 0x4845c), B its state 4 (vendor 0x48f2e). Vendor 0x48d6c is the switch.
fn speaker(b_mode: bool, on: bool) {
    if on {
        fld(b_mode, B + 0x28, 1 << 11);
        fld(false, B + 0x28, 1 << 10);
        fld(!b_mode, B + 0x28, 1 << 6);
        fld(true, B + 0x14, 1 << 10); // vendor 0x48e96
        fld(false, B + 0x14, 1 << 10);
    }
    if b_mode {
        fld(on, B + 0x20, 1);
    } else {
        fld(on, B, 0x580);
        fld(on, B + 0x20, 2);
    }
}

/// LDO_DCXO_REG1: supply voltage of the 26 MHz oscillator. It resets to 0x3c, at which the DAC is silent; the stock
/// firmware ramps it to 0x4b during boot.
const LDO_DCXO_V: u32 = 0x8200_1478;

fn set_oscillator_supply(target: u32) {
    let mut v = hw::adi_read(LDO_DCXO_V) & 0xff;
    while v != target {
        v = if v < target { v + 1 } else { v - 1 };
        hw::adi_write(LDO_DCXO_V, v);
        hw::delay_ms(2);
    }
}

/// PCM for the DMA tests: five notes of 0.2 s at 32 kHz, played in a loop.
static mut PCM: [i16; 32000] = [0; 32000];

fn fill_pcm(amp: i16) {
    let pcm = unsafe { &mut *core::ptr::addr_of_mut!(PCM) };
    for (i, s) in pcm.iter_mut().enumerate() {
        let period = [80, 64, 50, 40, 32][i / 6400];
        *s = if i % period < period / 2 { amp } else { -amp };
    }
}

/// DMA channels stock uses for the DAC: request 11 -> channel id 4 -> DA0, request 12 -> channel id 3 -> DA1.
const DMA_CH: [(u32, u32); 2] = [(0x2010_10c0, VBC), (0x2010_1080, VBC + 4)];

fn dma_wr(addr: u32, v: u32) {
    hw::wr(addr as usize, v);
}

fn dma_stop() {
    hw::wr((VBC + 0x18) as usize, 0);
    for (ch, _) in DMA_CH {
        dma_wr(ch + 0x08, 0);
        dma_wr(ch + 0x0c, 0x1f00_0000); // clear interrupt status
    }
}

/// Start both channels on `PCM`. `ring`: hardware address wrap (full channel), runs on its own. Otherwise one block
/// as stock programs it, which the caller has to re-arm when it is done.
fn dma_start(ring: bool) {
    let start = unsafe { core::ptr::addr_of!(PCM) } as u32;
    let bytes = 64000u32;
    dma_stop();
    dma_wr(0x2050_1080, 0x0009_d3d7); // AHB enables, stock's value (set alias)
    dma_wr(0x2010_2028, 4);
    dma_wr(0x2010_202c, 3);
    for (ch, fifo) in DMA_CH {
        dma_wr(ch + 0x08, 0x0003_0000);
        dma_wr(ch + 0x10, start);
        dma_wr(ch + 0x14, fifo);
        dma_wr(ch + 0x18, 0x5030_0140 | if ring { 1 << 22 } else { 0 });
        dma_wr(ch + 0x1c, if ring { 0x140 } else { bytes });
        if ring {
            dma_wr(ch + 0x20, 0x0fff_ff00);
            dma_wr(ch + 0x24, 2);
            dma_wr(ch + 0x28, (start + bytes - 2) & 0x0fff_ffff);
            dma_wr(ch + 0x2c, start & 0x0fff_ffff);
            dma_wr(ch + 0x34, 2);
            dma_wr(ch + 0x38, 0);
            dma_wr(ch + 0x3c, 0);
        }
        dma_wr(ch + 0x0c, 0x1f00_0002);
        dma_wr(ch + 0x08, 0x0002_0001);
    }
    hw::wr((VBC + 0x10) as usize, 0x9f9f);
    hw::wr((VBC + 0x18) as usize, 0x6000);
    hw::wr((VBC + 0x18) as usize, 0xe000);
}

/// Key 0: audio power-on, then DMA-fed playback, as a hardware ring buffer or as re-armed blocks (RIGHT switches).
/// LEFT = loudness. Shows the rate at which samples are actually consumed.
fn aud_test<D: Display>(d: &mut D, keys: &mut impl Keypad) {
    let (bg, fg, hi) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(255, 200, 0));
    let (good, bad) = (rgb(90, 230, 90), rgb(255, 90, 90));
    fill_rect(d, 0, 0, 240, 320, bg);
    draw_text(d, 0, 0, b"AUD test 17: DMA", hi, bg);
    let step = |d: &mut D, y: u16, name: &[u8]| {
        draw_text(d, 0, y, name, hi, bg);
        d.flush();
        hw::delay_ms(400);
    };
    // label + up to three 32-bit values
    let show = |d: &mut D, y: u16, v: &[u32]| {
        let mut l = [b' '; 29];
        for (i, x) in v.iter().enumerate() {
            hex(*x, 8, &mut l[2 + i * 9..]);
        }
        draw_text(d, 0, y, &l[..1 + v.len() * 9], fg, bg);
    };

    step(d, 18, b"1 AUD on");
    hw::wr((APB_EN + 0x1000) as usize, 1 << 28);
    hw::adi_write_or(MODULE_EN0, 1 << 4);
    hw::adi_write_or(ARM_CLK_EN0, 1 << 7 | 1 << 1 | 1);
    hw::set(AUDIO_CTL, 0x600);
    stock_aud_reset();
    hw::wr((AUD + 0x38) as usize, 0x9999);
    hw::wr((AUD + 0x3c) as usize, 1);
    let aud_ok = hw::rd((AUD + 0x38) as usize) & 0xffff == 0x9999;
    show(d, 30, &[hw::rd((AUD + 0x0c) as usize), hw::rd((AUD + 0x38) as usize), hw::rd(AUDIO_CTL) as u32]);
    draw_text(d, 160, 18, if aud_ok { b"OK" } else { b"dead" }, if aud_ok { good } else { bad }, bg);

    step(d, 50, b"2 VBC on");
    vendor_clocks();
    stock_vbc_on();
    let probe = || {
        hw::set(AUDIO_CTL, 0x160);
        hw::wr((VBC + 0x10) as usize, 159 << 8);
        hw::rd((VBC + 0x10) as usize)
    };
    let mut back = probe();
    if back & 0xffff != 0x9f00 {
        // vendor 0x8d004: VBC soft reset
        hw::wr(0x8b00_1068, 1 << 18);
        hw::delay_ms(2);
        hw::wr(0x8b00_2068, 1 << 18);
        hw::delay_ms(5);
        back = probe();
    }
    let vbc_ok = back & 0xffff == 0x9f00;
    show(d, 62, &[back, hw::rd((VBC + 0x44) as usize), hw::rd(AUDIO_CTL) as u32]);
    draw_text(d, 160, 50, if vbc_ok { b"OK" } else { b"dead" }, if vbc_ok { good } else { bad }, bg);

    step(d, 82, b"3 analog + speaker on");
    stock_open();
    stock_play();
    fld(true, B + 0x10, 0x0180); // DAC L/R power, before the DAC enables (vendor 0x488ca, 0x48864)
    fld(true, B + 0x1c, 0x3823); // DAC L/R and both output drivers (vendor 0x48876, 0x33dce(0), 0x33db2(0))
    fld(true, B + 0x20, 0x1084); // headphone mixer (vendor 0x488f0)
    fld(true, B + 0x20, 0x0820); // second output mixer (vendor 0x48ca2)
    fld(true, B + 0x20, 0x0300); // third output mixer (vendor 0x48bd0)
    // Digital side of the analog die: interface on (vendor 0x484fe) and DAC L/R on (vendor 0x4889a).
    fld(true, 0x8200_12b8, 0x1f);
    fld(true, 0x8200_12b0, 0x14);
    rmw(B + 0x18, !0x3f, 0x12); // output gains, vendor 0x483be(2)
    hw::wr((AUD + 0x10) as usize, 0x100);
    hw::wr((AUD + 0x14) as usize, 8);
    hw::wr((AUD + 0x38) as usize, 0x9999);
    hw::wr((AUD + 0x3c) as usize, 1);
    aud_rmw(0x00, !0, 1 << 2 | 1);
    aud_rmw(0x0c, !0xf, 3); // 32 kHz
    show(d, 94, &[hw::adi_read(B + 0x10), hw::adi_read(B + 0x1c), hw::adi_read(B + 0x20)]);
    show(d, 104, &[hw::adi_read(0x8200_12b0), hw::adi_read(0x8200_12b8), hw::adi_read(B + 0x18)]);

    // What the stock firmware's own turn-on code leaves in these registers (run in tools/vendor_audio_trace.py).
    let stock = [(B, 0xba00), (B + 0x10, 0x398d), (B + 0x1c, 0x3abf), (B + 0x20, 0x1ba4), (0x8200_12b8, 0x001f)];
    match stock.iter().find(|(reg, v)| hw::adi_read(*reg) != *v) {
        None => draw_text(d, 0, 120, b"registers same as stock", good, bg),
        Some((reg, _)) => {
            draw_text(d, 0, 120, b"differs from stock:", bad, bg);
            show(d, 132, &[*reg, hw::adi_read(*reg)]);
        }
    }

    const TESTS: [[&[u8]; 2]; 2] = [
        [b"1 DMA ring", b"hardware loops by itself"],
        [b"2 DMA blocks", b"restarted once a second"],
    ];
    let osc0 = hw::adi_read(LDO_DCXO_V);
    hw::adi_write_or(MODULE_EN0, 0xbf);
    hw::adi_write_or(ARM_CLK_EN0, 0xe7);
    hw::adi_write_or(0x8200_1410, 0xe);
    for (reg, v) in [(0x8200_1534, 0x132), (0x8200_151c, 0x20), (0x8200_14c4, 0x4000)] {
        hw::adi_write(reg, v);
    }
    set_oscillator_supply(0x4b);
    let aw = |off: u32, v: u32| hw::wr((AUD + off) as usize, v);
    let vbc = |o: u32| hw::rd((VBC + o) as usize);
    let dec = |out: &mut [u8], mut n: u32| {
        for c in out.iter_mut().rev() {
            *c = b'0' + (n % 10) as u8;
            n /= 10;
        }
    };
    let (mut test, mut loud) = (0usize, 1usize);
    'lab: loop {
        dma_stop();
        stock_aud_reset();
        stock_vbc_on();
        stock_open();
        stock_play();
        fld(true, B + 0x10, 0x0180);
        fld(true, B + 0x1c, 0x3823);
        fld(true, B + 0x20, 0x1ba4);
        fld(true, 0x8200_12b8, 0x1f);
        fld(true, 0x8200_12b0, 0x14);
        rmw(B + 0x24, 0xc000, 0x0444);
        rmw(B + 0x18, !0x1ff, 0x112);
        aw(0x10, 0x100);
        aw(0x14, 8);
        aw(0x38, 0x9999);
        aw(0x3c, 1);
        aw(0x00, 5);
        aud_rmw(0x0c, !0xf, 3); // 32 kHz
        hw::set(AUDIO_CTL, 0x160);
        vbc_output();
        fill_pcm([500i16, 1500, 4000, 8000][loud]);
        speaker(true, true);
        dma_start(test == 0);

        fill_rect(d, 0, 134, 240, 186, bg);
        draw_text(d, 0, 140, TESTS[test][0], good, bg);
        draw_text(d, 0, 154, TESTS[test][1], fg, bg);
        let mut l = *b"loudness 0 of 4   osc was 00";
        l[9] = b'1' + loud as u8;
        hex(osc0, 2, &mut l[26..]);
        draw_text(d, 0, 172, &l, fg, bg);
        draw_text(d, 0, 276, b"right  other method", hi, bg);
        draw_text(d, 0, 290, b"left   loudness", hi, bg);
        draw_text(d, 0, 304, b"OK     exit", hi, bg);
        d.flush();

        let src = || hw::rd(DMA_CH[0].0 as usize + 0x10);
        let (mut polled, mut shown, mut prev, mut moved, mut restarts) = (hw::millis(), hw::millis(), src(), 0u32, 0u32);
        loop {
            let now = src();
            // the source address only goes backwards when it wraps or is re-armed
            moved += if now >= prev { now - prev } else { 0 };
            prev = now;
            if test == 1 && hw::rd(DMA_CH[0].0 as usize + 0x0c) & 1 << 9 != 0 {
                dma_start(false);
                prev = src();
                restarts += 1;
            }
            let t = hw::millis();
            if t.wrapping_sub(shown) >= 2000 {
                let mut l = *b"samples per second 000000";
                dec(&mut l[19..], (moved as u64 * 500 / t.wrapping_sub(shown) as u64) as u32);
                fill_rect(d, 0, 196, 240, 78, bg);
                draw_text(d, 0, 198, &l, good, bg);
                let mut l = *b"restarts 0000";
                dec(&mut l[9..], restarts);
                draw_text(d, 0, 212, &l, fg, bg);
                let r = |ch: u32, o: u32| hw::rd((ch + o) as usize);
                show(d, 230, &[r(DMA_CH[0].0, 0x08), r(DMA_CH[0].0, 0x0c), r(DMA_CH[0].0, 0x10)]);
                show(d, 242, &[r(DMA_CH[1].0, 0x08), r(DMA_CH[1].0, 0x0c), r(DMA_CH[1].0, 0x10)]);
                show(d, 254, &[r(DMA_CH[0].0, 0x18), r(DMA_CH[0].0, 0x1c), vbc(0x18)]);
                d.flush();
                (shown, moved, prev) = (hw::millis(), 0, src());
            }
            if t.wrapping_sub(polled) < 30 {
                continue;
            }
            polled = t;
            let Some(e) = keys.poll() else { continue };
            if !e.pressed {
                continue;
            }
            match e.key {
                RIGHT => test = 1 - test,
                LEFT => loud = (loud + 1) % 4,
                OK => break 'lab,
                _ => continue,
            }
            continue 'lab;
        }
    }
    dma_stop();
    speaker(true, false);
}

/// Canaries: VBC FIFO level reg resets to 0x4444, Aud_dig DAC_SRC_CTL resets to 0x83f0 (0 = block unclocked).
fn canaries() -> (u32, u32) {
    (hw::rd((VBC + 0x1c0) as usize), hw::adi_read(0x8200_128c))
}

/// Set each clear bit of AHB_EN then APB_EN (set alias only), one at a time, stopping at the first one that
/// brings a canary alive. The bit about to be set is drawn BEFORE the write, so if the phone hangs the last
/// line on screen names the culprit. Returns the (register, bit) that worked.
fn scan<D: Display>(d: &mut D) -> Option<(u32, u32)> {
    hw::adi_write_or(MODULE_EN0, 1 << 4);
    hw::adi_write_or(ARM_CLK_EN0, 1 << 7 | 1 << 1 | 1);
    hw::set(GLOBAL_ARM_VB as usize, 1 << 7);
    let (bg, fg, hi) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(255, 200, 0));
    for (reg, name) in [(AHB_EN, &b"AHB"[..]), (APB_EN, &b"APB"[..]), (GEN_EN, &b"GEN"[..])] {
        for bit in 0..32u32 {
            if hw::rd(reg as usize) >> bit & 1 != 0 {
                continue;
            }
            let mut b = *b"try AHB bit 00   ";
            b[4..7].copy_from_slice(name);
            b[12] = b'0' + (bit / 10) as u8;
            b[13] = b'0' + (bit % 10) as u8;
            fill_rect(d, 0, 200, 240, 10, bg);
            draw_text(d, 0, 200, &b, hi, bg);
            d.flush();
            hw::wr((reg + 0x1000) as usize, 1 << bit);
            hw::delay_ms(30);
            let (v, a) = canaries();
            if v != 0 || a != 0 {
                let mut r = [b' '; 30];
                r[..6].copy_from_slice(b"ALIVE ");
                r[6..9].copy_from_slice(name);
                r[10] = b'0' + (bit / 10) as u8;
                r[11] = b'0' + (bit % 10) as u8;
                hex(v, 8, &mut r[13..]);
                hex(a, 4, &mut r[22..]);
                fill_rect(d, 0, 212, 240, 10, bg);
                draw_text(d, 0, 212, &r, fg, bg);
                d.flush();
                return Some((reg, bit));
            }
        }
    }
    None
}


// ---- Replica of the stock analog-codec bring-up (vendor ps.bin 0x4852c init, 0x485ee power-up) ----
// B = Aud_ana base. fld(set, reg, mask) is the vendor helper at 0x48288 (read-modify-write over ADI).
const B: u32 = 0x8200_1380;
/// Vendor default table for B+0x00..B+0x44 (ps.bin 0x9aff4).
const ANA_DEFAULT: [u16; 18] = [
    0xbb80, 0x840c, 0x1200, 0xe060, 0x3d8d, 0x2400, 0x0012, 0x0000, 0x0000, 0x1444, 0x0040, 0x0023, 0x0000,
    0xffff, 0x0000, 0x2cd8, 0x7e6c, 0x3820,
];

fn fld(set: bool, reg: u32, mask: u32) {
    let v = hw::adi_read(reg);
    hw::adi_write(reg, if set { v | mask } else { v & !mask });
}

/// Poll `reg & mask == mask` for up to `ms` milliseconds.
fn wait_bits(reg: u32, mask: u32, ms: u32) -> bool {
    let t = hw::millis();
    while hw::millis().wrapping_sub(t) < ms {
        if hw::adi_read(reg) & mask == mask {
            return true;
        }
        hw::delay_ms(5);
    }
    false
}

/// vendor 0x4852c. Returns true if the clock-ready bits (B+0x54 bits 12 and 10) came up.
fn stock_init() -> bool {
    if hw::adi_read(B + 0x54) & 0x1400 == 0x1400 {
        return true; // already up (the vendor routine returns early)
    }
    fld(false, B + 0x2c, 0x10);
    fld(true, B + 0x2c, 0x01);
    fld(false, B + 0x3c, 0x01);
    let mut saved = [0u16; 18];
    for (i, s) in saved.iter_mut().enumerate() {
        *s = hw::adi_read(B + 4 * i as u32) as u16;
    }
    for (i, v) in ANA_DEFAULT.iter().enumerate() {
        hw::adi_write(B + 4 * i as u32, *v as u32);
    }
    hw::adi_write(B + 0x50, 0);
    fld(true, B + 0x1c, 0x04);
    hw::delay_ms(10);
    hw::adi_write(B + 0x54, 0x6006);
    hw::adi_write(B + 0x54, 0xe006);
    hw::delay_ms(10);
    let ok = wait_bits(B + 0x54, 0x1400, 1000);
    for (i, v) in saved.iter().enumerate() {
        hw::adi_write(B + 4 * i as u32, *v as u32);
    }
    ok
}

/// vendor 0x485ee (only when the clocks are ready). Returns true if bits 4 and 3 of B+0x54 came up.
fn stock_power_up() -> bool {
    if hw::adi_read(B + 0x54) & 0x1400 != 0x1400 {
        return false;
    }
    if hw::adi_read(B + 0x54) >> 3 & 3 == 3 {
        return true;
    }
    let was_on = hw::adi_read(B + 0x14) & 0x800 != 0;
    if !was_on {
        fld(false, B, 0x2000);
        fld(false, B, 0x1000);
        fld(false, B, 0x0800);
    }
    fld(false, B + 0x54, 0x200);
    fld(true, B + 0x54, 0x100);
    fld(true, B + 0x54, 0x20);
    hw::delay_ms(10);
    fld(true, B + 0x54, 0x80);
    hw::delay_ms(100);
    fld(true, B + 0x54, 0x200);
    let ok = wait_bits(B + 0x54, 0x18, 1000);
    if !was_on {
        fld(true, B, 0x2000);
        fld(true, B, 0x1000);
        fld(true, B, 0x0800);
    }
    ok
}

fn rmw(reg: u32, keep: u32, or: u32) {
    let v = hw::adi_read(reg);
    hw::adi_write(reg, (v & keep) | or);
}

/// vendor 0x487d0 (open, "on" path): AUD_EN, power/clock bits, 0x48360, init, then the last enables.
/// (The vendor also calls 0x484fe, which writes a register in another block; not replicated.)
fn stock_open() -> bool {
    fld(true, MODULE_EN0, 0x10);
    fld(true, B, 0x8000); // 0x4832e
    fld(true, B, 0x2000); // 0x48e5a(0)
    fld(true, B, 0x0200);
    fld(true, B + 0x10, 0x2000 | 0x1000 | 0x0800); // 0x48360(1)
    rmw(B + 0x10, !0xf, 0xd);
    let ok = stock_init();
    fld(true, B + 0x2c, 0x20); // 0x487be(1)
    fld(true, B, 0x1000); // 0x485e4(1)
    fld(true, B, 0x0800); // 0x48e74(1)
    ok
}

/// vendor 0x48962: analog output routing in B+0x3c / B+0x40 / B+0x44.
fn route_config() {
    rmw(B + 0x40, 0x9fff, 0x6000);
    rmw(B + 0x40, 0xe7ff, 0x1800);
    rmw(B + 0x3c, 0x8fff, 0x2000);
    rmw(B + 0x3c, 0xf3ff, 0x0c00);
    rmw(B + 0x40, 0xf9ff, 0x0600);
    rmw(B + 0x3c, 0xfcff, 0);
    rmw(B + 0x40, 0xfe7f, 0);
    rmw(B + 0x3c, !0xe0, 0xc0);
    rmw(B + 0x40, !0x70, 0x60);
    rmw(B + 0x3c, !0x18, 0x18);
    rmw(B + 0x40, !0x0c, 0x0c);
    rmw(B + 0x3c, !0x06, 0);
    rmw(B + 0x40, !0x03, 0);
    rmw(B + 0x44, 0x1fff, 0x2000);
    rmw(B + 0x44, 0xe3ff, 0x1800);
    rmw(B + 0x44, 0xfcff, 0);
    rmw(B + 0x44, !0xc0, 0);
}

/// vendor 0x48af4 ("on" path): route, power-up, then the B+0x1c enable dance. Returns the power-up result.
fn stock_play() -> bool {
    route_config();
    let ok = stock_power_up();
    fld(true, B + 0x1c, 0x04); // 0x48eda(1)
    fld(false, B + 0x1c, 0x10);
    fld(false, B + 0x1c, 0x08);
    rmw(B + 0x1c, !0x200, 0x400); // 0x483fa(1)
    rmw(B + 0x1c, !0x80, 0x100); // 0x4842c(1)
    fld(true, B + 0x1c, 0x10);
    fld(true, B + 0x1c, 0x08);
    hw::delay_ms(10);
    rmw(B + 0x1c, !0x400, 0x200); // 0x483fa(0)
    rmw(B + 0x1c, !0x100, 0x80); // 0x4842c(0)
    ok
}

/// Is Aud_dig responding to writes? Toggles bit 0 of AUD_TOP_CTL (0x1280) and sees whether it sticks; restores it.
fn dig_writable() -> bool {
    let v = hw::adi_read(0x8200_1280);
    hw::adi_write(0x8200_1280, v ^ 1);
    let stuck = hw::adi_read(0x8200_1280) != v;
    hw::adi_write(0x8200_1280, v);
    stuck
}

/// Toggle every bit of the three live Aud_if registers (0x10c0/c4/c8) and of the audio enables
/// (ARM_CLK_EN0 / MODULE_EN0 only when the bit is clear), one at a time. After each, check whether
/// Aud_dig became writable or the VBC FIFO register came alive; restore the bit unless it did.
fn scan_if<D: Display>(d: &mut D) -> Option<(u32, u32)> {
    let (bg, fg, hi) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(255, 200, 0));
    for reg in [0x8200_10c0u32, 0x8200_10c4, 0x8200_10c8, ARM_CLK_EN0, MODULE_EN0] {
        let enable = reg == ARM_CLK_EN0 || reg == MODULE_EN0;
        for bit in 0..16u32 {
            let orig = hw::adi_read(reg);
            if enable && orig >> bit & 1 != 0 {
                continue; // never clear an enable bit the phone needs
            }
            let mut b = *b"try 0000 bit 00   ";
            hex(reg & 0xffff, 4, &mut b[4..8]);
            b[13] = b'0' + (bit / 10) as u8;
            b[14] = b'0' + (bit % 10) as u8;
            fill_rect(d, 0, 200, 240, 10, bg);
            draw_text(d, 0, 200, &b, hi, bg);
            d.flush();
            hw::adi_write(reg, orig ^ (1 << bit));
            hw::delay_ms(20);
            let hit = dig_writable() || hw::rd((VBC + 0x1c0) as usize) != 0;
            if hit {
                let mut r = [b' '; 30];
                r[..6].copy_from_slice(b"ALIVE ");
                hex(reg & 0xffff, 4, &mut r[6..10]);
                r[11] = b'.';
                r[12] = b'0' + (bit / 10) as u8;
                r[13] = b'0' + (bit % 10) as u8;
                fill_rect(d, 0, 212, 240, 10, bg);
                draw_text(d, 0, 212, &r, fg, bg);
                d.flush();
                return Some((reg, bit));
            }
            hw::adi_write(reg, orig); // restore
        }
    }
    None
}

fn tone_stop() {
    hw::clr((VBC + 0x18) as usize, 1 << 15);
}

#[no_mangle]
pub extern "C" fn __main() -> ! {
    hw::apply_pinmap(&pinmap::PINMAP);
    let mut lcm = Lcm::new(0);
    let Some(kind) = panel::identify(panel::read_id(&mut lcm)) else {
        loop {
            hw::delay_ms(1000);
        }
    };
    panel::init(&mut lcm, kind);
    let fb: &'static mut [u16] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMEBUF) };
    let mut lcd = LcdcDisplay::new(&lcm, fb, 240, 320);
    set_backlight_percent(100);
    let mut keys = SprdKeypad::new(&KEYMAP, 0x1f, 0x4f, END);

    let (bg, fg, dim, hi, warn) = (rgb(0, 0, 0), rgb(220, 220, 220), rgb(120, 120, 120), rgb(255, 200, 0), rgb(255, 90, 90));
    let (mut page, mut reg, mut bit) = (0usize, 0u32, 0u32);
    let mut log = [b' '; 30];
    log[..5].copy_from_slice(b"ready");
    loop {
        while let Some(e) = keys.poll() {
            if !e.pressed {
                continue;
            }
            let p = &PAGES[page];
            let addr = p.base + reg * p.stride;
            let top = if p.kind == Kind::Adi { 15 } else { 31 };
            match e.key {
                SOFT_L => (page, reg, bit) = ((page + PAGES.len() - 1) % PAGES.len(), 0, 0),
                SOFT_R => (page, reg, bit) = ((page + 1) % PAGES.len(), 0, 0),
                UP => reg = (reg + p.count - 1) % p.count,
                DOWN => reg = (reg + 1) % p.count,
                LEFT => bit = (bit + top) % (top + 1),
                RIGHT => bit = (bit + 1) % (top + 1),
                OK => {
                    // The global page is read-only except arm_vb_acc itself.
                    // Chip clock-enable registers: only SET bits, through the set alias (+0x1000); never clear.
                    let ok = if addr == GLB40 {
                        // stock sets bit 12 here when it configures the 0x8d200000 clock block; set-only, direct write
                        read(p, reg) >> bit & 1 == 0 && {
                            hw::wr(GLB40 as usize, read(p, reg) | 1 << bit);
                            true
                        }
                    } else if addr == APB_EN || addr == AHB_EN || addr == GEN_EN {
                        read(p, reg) >> bit & 1 == 0 && {
                            hw::wr((addr + 0x1000) as usize, 1 << bit);
                            true
                        }
                    } else {
                        write(p.kind, addr, read(p, reg) ^ (1 << bit))
                    };
                    log = [b' '; 30];
                    log[..4].copy_from_slice(if ok { b"xor " } else { b"deny" });
                    hex(addr & 0xffff, 4, &mut log[5..]);
                    log[9] = b'.';
                    log[10] = b'0' + (bit / 10) as u8;
                    log[11] = b'0' + (bit % 10) as u8;
                }
                CALL => {
                    write(Kind::Apb, GLOBAL_ARM_VB, hw::rd(GLOBAL_ARM_VB as usize) | 1 << 7);
                    log = [b' '; 30];
                    log[..13].copy_from_slice(b"arm_vb_acc=1 ");
                }
                k if k == DIGIT0 + 1 => {
                    // Un-gate the audio blocks: AUD_EN + audio clocks (read-modify-write, reversible with OK).
                    hw::adi_write_or(MODULE_EN0, 1 << 4);
                    hw::adi_write_or(ARM_CLK_EN0, 1 << 7 | 1 << 1 | 1);
                    log = [b' '; 30];
                    log[..14].copy_from_slice(b"audio clk/en 1");
                }
                k if k == DIGIT0 + 2 => {
                    log = [b' '; 30];
                    match scan(&mut lcd) {
                        Some((r, b)) => {
                            log[..4].copy_from_slice(b"HIT ");
                            hex(r & 0xffff, 4, &mut log[4..]);
                            log[9] = b'.';
                            log[10] = b'0' + (b / 10) as u8;
                            log[11] = b'0' + (b % 10) as u8;
                        }
                        None => {
                            log[..8].copy_from_slice(b"scan: no");
                            fill_rect(&mut lcd, 0, 212, 240, 10, rgb(0, 0, 0));
                            draw_text(&mut lcd, 0, 212, b"scan done: no canary woke", rgb(255, 200, 0), rgb(0, 0, 0));
                            lcd.flush();
                        }
                    }
                    hw::delay_ms(8000); // leave the result on screen; the redraw below would overwrite it
                }
                k if k == DIGIT0 + 3 || k == DIGIT0 + 4 => {
                    let ok = if k == DIGIT0 + 3 { stock_open() } else { stock_play() };
                    log = [b' '; 30];
                    log[..7].copy_from_slice(if k == DIGIT0 + 3 { b"open   " } else { b"play   " });
                    log[7..11].copy_from_slice(if ok { b"ok  " } else { b"FAIL" });
                    hex(hw::adi_read(B + 0x54), 4, &mut log[12..]);
                }
                k if k == DIGIT0 + 5 => {
                    log = [b' '; 30];
                    match scan_if(&mut lcd) {
                        Some((r, b)) => {
                            log[..4].copy_from_slice(b"HIT ");
                            hex(r & 0xffff, 4, &mut log[4..]);
                            log[9] = b'.';
                            log[10] = b'0' + (b / 10) as u8;
                            log[11] = b'0' + (b % 10) as u8;
                        }
                        None => {
                            log[..8].copy_from_slice(b"if: none");
                            fill_rect(&mut lcd, 0, 212, 240, 10, rgb(0, 0, 0));
                            draw_text(&mut lcd, 0, 212, b"scan done: Aud_dig stays dead", rgb(255, 200, 0), rgb(0, 0, 0));
                            lcd.flush();
                        }
                    }
                    hw::delay_ms(8000);
                }
                k if k == DIGIT0 + 6 => {
                    // Baseline of OUR state, same layout as the `audiohook` snapshot of the stock firmware.
                    let mut d = dump::Dump::new();
                    d.collect(false);
                    let mut scroll = 0usize;
                    'view: loop {
                        fill_rect(&mut lcd, 0, 0, 240, 14, rgb(0, 0, 0));
                        draw_text(&mut lcd, 0, 2, b"dump (lab) U/D scroll, other key exits", hi, bg);
                        let total = d.render(&mut lcd, 14, 28, scroll);
                        lcd.flush();
                        loop {
                            match keys.poll() {
                                Some(e) if e.pressed && e.key == DOWN && scroll + 28 < total => {
                                    scroll += 14;
                                    break;
                                }
                                Some(e) if e.pressed && e.key == UP => {
                                    scroll = scroll.saturating_sub(14);
                                    break;
                                }
                                Some(e) if e.pressed && e.key != DOWN => break 'view,
                                _ => hw::delay_ms(20),
                            }
                        }
                    }
                    log = [b' '; 30];
                    log[..4].copy_from_slice(b"dump");
                }
                k if k == DIGIT0 + 7 => {
                    let r = vendor_clocks();
                    log = [b' '; 30];
                    // apb | +ahb | +ana : "fifo(1c0)/vbc010 readback"
                    hex(r[0].0, 4, &mut log[0..]);
                    hex(r[0].1, 4, &mut log[5..]);
                    hex(r[1].0, 4, &mut log[10..]);
                    hex(r[1].1, 4, &mut log[15..]);
                    hex(r[2].0, 4, &mut log[20..]);
                    hex(r[2].1, 4, &mut log[25..]);
                }
                k if k == DIGIT0 + 8 => {
                    log = [b' '; 30];
                    match stock_regs(&mut lcd) {
                        Some(i) => {
                            log[..6].copy_from_slice(b"ALIVE ");
                            hex(STOCK_REGS[i].0, 8, &mut log[6..]);
                        }
                        None => {
                            log[..9].copy_from_slice(b"regs: no ");
                            fill_rect(&mut lcd, 0, 212, 240, 10, rgb(0, 0, 0));
                            draw_text(&mut lcd, 0, 212, b"all stock regs written: VBC dead", rgb(255, 200, 0), rgb(0, 0, 0));
                            lcd.flush();
                        }
                    }
                    hw::delay_ms(8000);
                }
                k if k == DIGIT0 + 9 => {
                    // may hang the bus if the DSP matrix is unclocked: say what we are about to do first
                    fill_rect(&mut lcd, 0, 212, 240, 10, rgb(0, 0, 0));
                    draw_text(&mut lcd, 0, 212, b"reading VBC via AHB 10630000...", hi, bg);
                    lcd.flush();
                    hw::delay_ms(300);
                    let r = ahb_probe();
                    log = [b' '; 30];
                    for (n, v) in r.iter().enumerate() {
                        hex(*v, 4, &mut log[n * 5..]);
                    }
                }
                k if k == DIGIT0 => {
                    aud_test(&mut lcd, &mut keys);
                    log = [b' '; 30];
                    log[..8].copy_from_slice(b"AUD test");
                }
                STAR => {
                    tone_start();
                    log = [b' '; 30];
                    log[..10].copy_from_slice(b"tone start");
                }
                POUND => {
                    tone_stop();
                    log = [b' '; 30];
                    log[..9].copy_from_slice(b"tone stop");
                }
                _ => {}
            }
        }

        let p = &PAGES[page];
        fill_rect(&mut lcd, 0, 0, 240, 320, bg);
        draw_text(&mut lcd, 0, 0, b"audiolab", hi, bg);
        draw_text(&mut lcd, 72, 0, p.name, fg, bg);
        let (cols, cw, digits) = if p.kind == Kind::Adi { (3u32, 80u16, 4) } else { (2u32, 120u16, 8) };
        for i in 0..p.count {
            let (x, y) = ((i % cols) as u16 * cw, 14 + (i / cols) as u16 * 10);
            let mut b = [b' '; 14];
            hex(p.base + i * p.stride & 0xfff, 3, &mut b);
            b[3] = b':';
            hex(read(p, i), digits, &mut b[4..]);
            let sel = i == reg;
            draw_text(&mut lcd, x, y, &b[..4 + digits], if sel { hi } else { fg }, bg);
        }
        // bit cursor for the selected register
        let v = read(p, reg);
        let mut l = [b' '; 30];
        l[..4].copy_from_slice(b"bit ");
        l[4] = b'0' + (bit / 10) as u8;
        l[5] = b'0' + (bit % 10) as u8;
        l[6] = b'=';
        l[7] = b'0' + (v >> bit & 1) as u8;
        draw_text(&mut lcd, 0, 250, &l[..8], hi, bg);
        let mut b = [b' '; 30];
        b[..4].copy_from_slice(b"g44=");
        hex(hw::rd(GLOBAL_ARM_VB as usize), 8, &mut b[4..]);
        b[12..16].copy_from_slice(b" cnt");
        hex(hw::rd((VBC + 0x20) as usize), 8, &mut b[16..]);
        draw_text(&mut lcd, 0, 262, &b[..24], fg, bg);
        draw_text(&mut lcd, 0, 280, b"L/R page  U/D reg  </> bit", dim, bg);
        draw_text(&mut lcd, 0, 290, b"OK toggle  CALL arm  * tone", dim, bg);
        draw_text(&mut lcd, 0, 300, b"0 AUD TEST  1 clk 3 open 4 play", dim, bg);
        draw_text(&mut lcd, 0, 310, &log, warn, bg);
        lcd.flush();
        hw::delay_ms(100);
    }
}
