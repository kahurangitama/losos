//! SIM card interface: one ISO 7816 controller at 0x8900_0000 that both card slots share. Polled, no DMA, every wait bounded.
//!
//! The datasheet text we have does not describe the block. Registers and order come from the stock firmware's code (docs/GSM.md
//! lists the functions); names of single bits are inferred from how it uses them. On the phone it reports an empty slot correctly and has read a card.
use crate::hw::{adi_read, adi_write, adi_write_clr, adi_write_or, apb_power_off, apb_power_on, apb_reset, clr, delay_ms, millis, rd, set, wr};
use sc_gsm::atr::Atr;
use sc_gsm::bcd::Digits;
use sc_gsm::sim::{alpha, file, Error, PinState, Sim};
use sc_gsm::t0::{self, Port};
use sc_hal::sim::{SimProbe, SimState};

const BASE: usize = 0x8900_0000;
const TX: usize = BASE;
const RX: usize = BASE + 0x04;
const INT_RAW: usize = BASE + 0x08;
const INT_MASKED: usize = BASE + 0x0c;
const INT_ENABLE: usize = BASE + 0x10;
const INT_CLEAR: usize = BASE + 0x14;
const CTL0: usize = BASE + 0x18;
const CTL1: usize = BASE + 0x1c;
const ETU: usize = BASE + 0x20;
const WATERMARK: usize = BASE + 0x24;
const ETU2: usize = BASE + 0x34;
const RX_BLOCK: usize = BASE + 0x3c;
/// Bits 6:0 bytes waiting in the receive FIFO, bits 14:8 in the transmit FIFO.
const COUNT: usize = BASE + 0x40;

const LINE_DEFAULT: u32 = 0x2003;
/// Flipping these turns the bit convention around.
const CONVENTION: u32 = 3;
const PARITY: u32 = 4;
const TX_RESET: u32 = 1 << 5;
const RX_RESET: u32 = 1 << 4;
const RST_HIGH: u32 = 1 << 6;
const ACTIVE: u32 = 1 << 7;
const RX_ON: u32 = 1 << 9;
const TX_ON: u32 = 1 << 10;
const IO_OFF: u32 = 1 << 15;
const CARD_CLOCK: u32 = 1 << 11;

const APB_SIM: u32 = 1 << 2;
const APB_RST_SIM: u32 = 1 << 7;
/// Bits 3:2 connect the controller to a slot.
const SLOT_MUX: usize = 0x8b00_01e0;

/// Card clock 26 MHz / 8 = 3.25 MHz; one bit lasts 372 card clocks.
const ETU_CLOCKS: u32 = 8 * 372;
const FIFO: usize = 0x40;
/// Longest pause the card may make inside a command (its waiting time is 1.1 s by default; stock allows 2.5 s).
const WAIT_MS: u32 = 2500;

/// Voltage and power-down registers on the analog die, per slot.
const LDO: [(u32, u32); 2] = [(0x8200_1444, 0x8200_1448), (0x8200_1450, 0x8200_1454)];

pub(crate) struct Controller {
    slot: usize,
    /// Extra pause after each byte sent, in ms; 0 = the card takes them back to back.
    gap_ms: u32,
}

impl Controller {
    fn new(slot: usize) -> Self {
        apb_power_on(APB_SIM);
        apb_reset(APB_RST_SIM);
        wr(SLOT_MUX, rd(SLOT_MUX) & !0xc | (slot as u32) << 2);
        Controller { slot, gap_ms: 0 }
    }

    /// Cold reset (ISO 7816-3 §6.2.2: supply, clock, then RST high). `line` = value for the convention and parity bits.
    fn activate(&mut self, mv: u32, line: u32) {
        self.gap_ms = 0;
        wr(RX_BLOCK, rd(RX_BLOCK) & 0xff00 | 1);
        clr(CTL1, 1 << 12 | CARD_CLOCK | 0x700);
        set(CTL1, 0x200);
        wr(ETU, ETU_CLOCKS);
        wr(ETU2, ETU_CLOCKS);
        for a in [INT_RAW, INT_MASKED, INT_ENABLE] {
            wr(a, 0);
        }
        wr(INT_CLEAR, 0x1ff);
        wr(CTL0, line);
        wr(WATERMARK, 0);
        wr(BASE + 0x28, 0x505);
        wr(BASE + 0x2c, 0x802);
        wr(BASE + 0x38, 0x802 >> 3);
        wr(BASE + 0x30, 0);
        self.reset_fifo(TX_RESET | RX_RESET);

        let (volt, power) = LDO[self.slot];
        adi_write(volt, adi_read(volt) & !0xff | (mv - 1200) / 10);
        adi_write_clr(power, 1);
        delay_ms(2);
        set(CTL0, TX_ON | RX_ON);
        set(CTL0, ACTIVE);
        set(CTL1, CARD_CLOCK);
        delay_ms(1);
        clr(CTL0, IO_OFF);
        delay_ms(20);
        set(CTL0, RST_HIGH);
    }

    /// Reverse order: RST low, clock, data line, supply. Leaves the supply off long enough for the card to forget everything.
    fn deactivate(&mut self) {
        clr(CTL0, RST_HIGH);
        delay_ms(1);
        clr(CTL1, CARD_CLOCK);
        delay_ms(1);
        set(CTL0, IO_OFF);
        delay_ms(1);
        adi_write_or(LDO[self.slot].1, 1);
        delay_ms(20);
    }

    fn reset_fifo(&mut self, which: u32) {
        set(CTL0, which);
        for _ in 0..10 {
            core::hint::spin_loop();
        }
        clr(CTL0, which);
    }

    /// The next byte from the card; `idle` runs while it is waited for.
    fn byte(&mut self, timeout_ms: u32, idle: &mut dyn FnMut()) -> Option<u8> {
        let t = millis();
        loop {
            // the time is taken first, so a byte that arrives at the last moment still counts
            let late = millis().wrapping_sub(t) >= timeout_ms;
            if rd(COUNT) & 0x7f != 0 {
                return Some(rd(RX) as u8);
            }
            if late {
                return None;
            }
            idle();
            crate::task::rest();
        }
    }

    /// Bytes still to be sent fall to `n` or below.
    fn wait_tx(&mut self, n: usize, idle: &mut dyn FnMut()) -> bool {
        let t = millis();
        while (rd(COUNT) >> 8 & 0x7f) as usize > n {
            if millis().wrapping_sub(t) > 500 {
                return false;
            }
            idle();
            crate::task::rest();
        }
        true
    }

    /// Read the answer to reset. `Err(true)`: something came, but nothing valid; `Err(false)`: silence.
    fn answer(&mut self) -> Result<Atr, bool> {
        let mut a = Atr::default();
        let mut timeout = 300;
        loop {
            let Some(b) = self.byte(timeout, &mut || ()) else { return Err(!a.bytes().is_empty()) };
            timeout = 1200;
            match a.push(b) {
                Ok(true) => return if a.checksum_ok() { Ok(a) } else { Err(true) },
                Ok(false) => {}
                Err(_) => return Err(true),
            }
        }
    }

    fn transmit(&mut self, bytes: &[u8], idle: &mut dyn FnMut()) -> bool {
        // the card needs 16 bit times (1.8 ms) between its last byte and our first
        delay_ms(3);
        clr(CTL0, TX_ON);
        self.reset_fifo(TX_RESET);
        set(CTL0, TX_ON | RX_ON);
        for &b in bytes {
            if self.gap_ms > 0 {
                if !self.wait_tx(0, idle) {
                    return false;
                }
                delay_ms(self.gap_ms);
            }
            if !self.wait_tx(FIFO - 1, idle) {
                return false;
            }
            wr(TX, b as u32);
        }
        self.wait_tx(0, idle)
    }

    fn registers(&self) -> [u32; 4] {
        [rd(INT_RAW), rd(CTL0), rd(CTL1), rd(COUNT)]
    }
}

impl Port for Controller {
    fn send(&mut self, bytes: &[u8]) -> bool {
        self.transmit(bytes, &mut || ())
    }
    fn recv(&mut self) -> Option<u8> {
        self.byte(WAIT_MS, &mut || ())
    }
}

/// The card with something else to do while it is waited for.
struct Shared<'a>(&'a mut Controller, &'a mut dyn FnMut());

impl Port for Shared<'_> {
    fn send(&mut self, bytes: &[u8]) -> bool {
        self.0.transmit(bytes, self.1)
    }
    fn recv(&mut self) -> Option<u8> {
        self.0.byte(WAIT_MS, self.1)
    }
}

/// `Sim::authenticate` that keeps calling `idle` while the card works.
pub(crate) fn authenticate(sim: &mut Sim<Controller>, random: &[u8; 16], idle: &mut dyn FnMut()) -> Result<([u8; 4], [u8; 8]), Error> {
    Sim::new(Shared(&mut sim.port, idle)).authenticate(random)
}

impl Drop for Controller {
    fn drop(&mut self) {
        wr(INT_ENABLE, 0);
        self.deactivate();
        apb_power_off(APB_SIM);
    }
}

/// Power the card in `slot` (0 or 1), read what identifies its network, power it down again. Never writes to the card; `pin` as in `Platform::sim_probe`.
pub fn probe(slot: usize, pin: &str) -> SimProbe {
    let mut out = SimProbe::default();
    let Some(mut sim) = open(slot, &mut out) else { return out };
    out.state = match read(&mut sim, &mut out, pin) {
        Ok(()) => SimState::Ready,
        Err(e) => failed(e, &mut out),
    };
    out.regs = sim.port.registers();
    out
}

/// Unlock the card and get the subscriber's number from it. The card stays powered while the result lives, with the GSM directory selected.
pub(crate) fn identify(slot: usize, pin: &str, out: &mut SimProbe) -> Option<(Sim<Controller>, Digits)> {
    let mut sim = open(slot, out)?;
    let mut number = || {
        let state = sim.select_dir(file::DF_GSM)?;
        out.tries = state.tries;
        unlock(&mut sim, state, pin)?;
        sim.imsi()
    };
    match number() {
        Ok(imsi) => {
            out.network.copy_from_slice(&imsi.as_str().as_bytes()[..5]); // `imsi` guarantees at least 6 digits
            out.state = SimState::Ready;
            Some((sim, imsi))
        }
        Err(e) => {
            out.state = failed(e, out);
            None
        }
    }
}

/// Power the card up and read its answer to reset; without a result `out.state` says why.
fn open(slot: usize, out: &mut SimProbe) -> Option<Sim<Controller>> {
    out.state = SimState::NoAnswer;
    let mut port = Controller::new(slot.min(1));
    'search: for mv in [1800, 3000] {
        for (i, flip) in [0, 0, CONVENTION, PARITY, CONVENTION | PARITY].into_iter().enumerate() {
            port.activate(mv, LINE_DEFAULT ^ flip);
            let answer = port.answer();
            out.regs = port.registers();
            match answer {
                Ok(atr) => {
                    let b = atr.bytes();
                    out.atr[..b.len()].copy_from_slice(b);
                    out.atr_len = b.len() as u8;
                    out.mv = mv as u16;
                    out.line = ((LINE_DEFAULT ^ flip) & 7) as u8;
                    if atr.guard != 0 && atr.guard != 255 {
                        port.gap_ms = (12 + atr.guard as u32) * ETU_CLOCKS / 26_000 + 1;
                    }
                    if atr.specific && atr.speed != 0x11 {
                        // the card fixes a speed this driver does not set
                        out.state = SimState::Failed;
                        return None;
                    }
                    break 'search;
                }
                Err(noise) => {
                    port.deactivate();
                    if noise {
                        out.state = SimState::BadAnswer;
                    } else if i > 0 {
                        // silent twice: the line settings do not matter, try the next voltage
                        break;
                    }
                }
            }
        }
    }
    (out.atr_len != 0).then(|| Sim::new(port))
}

fn failed(e: Error, out: &mut SimProbe) -> SimState {
    match e {
        Error::Locked => return SimState::PinNeeded,
        Error::WrongPin => return SimState::PinWrong,
        Error::Blocked => return SimState::Blocked,
        Error::Card(sw) => out.sw = sw,
        Error::NotFound => out.sw = 0x9404,
        Error::Link(t0::Error::Procedure(b)) => out.sw = b as u16,
        _ => {}
    }
    SimState::Failed
}

fn read(sim: &mut Sim<Controller>, out: &mut SimProbe, typed: &str) -> Result<(), Error> {
    let id = sim.iccid()?;
    copy_tail(id.as_str(), &mut out.iccid_tail);
    let pin = sim.select_dir(file::DF_GSM)?;
    out.tries = pin.tries;
    if pin.enabled && pin.tries == 0 {
        return Err(Error::Blocked);
    }
    unlock(sim, pin, typed)?;
    let imsi = sim.imsi()?;
    out.network.copy_from_slice(&imsi.as_str().as_bytes()[..5]); // `imsi` guarantees at least 6 digits
    // optional files: many cards have no name
    let mut name = [0; 16];
    if let Ok(n) = sim.operator_name(&mut name) {
        let mut len = 0;
        alpha(&name[..n], &mut |c| {
            if len + c.len_utf8() <= out.name.len() {
                len += c.encode_utf8(&mut out.name[len..]).len();
            }
        });
        out.name_len = len as u8;
    }
    sim.select_dir(file::DF_TELECOM)?;
    out.sms_slots = sim.select_file(file::SMS).map_or(0, |f| f.records());
    out.has_centre = matches!(sim.sms_centre(), Ok(Some(_)));
    Ok(())
}

/// Enter the PIN the user typed if the card wants one. Never spends the last try.
fn unlock(sim: &mut Sim<Controller>, pin: PinState, typed: &str) -> Result<(), Error> {
    if !pin.enabled {
        return Ok(());
    }
    if pin.tries == 0 {
        return Err(Error::Blocked);
    }
    if typed.is_empty() || pin.tries < 2 {
        return Err(Error::Locked);
    }
    sim.verify_pin(typed)
}

fn copy_tail(s: &str, out: &mut [u8]) {
    let b = s.as_bytes();
    if b.len() >= out.len() {
        out.copy_from_slice(&b[b.len() - out.len()..]);
    }
}
