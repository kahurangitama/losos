//! Patch a stock SC6531E flash dump so that control goes to our firmware: from the reset handler when it has a start of its own
//! ([`RESET`]), otherwise after the vendor's hardware init (ADI/pins, clocks, PSRAM controller, boot stages), instead of the
//! vendor RTOS.
//!
//! Stock Ergo E281 reset path (ps at 0x90b34): `blx 0x73a` (ADI/pins), `blx 0x550`, `blx 0xed0`
//! (hardware init stage: clocks 0x8b00004c, EMC/PSRAM 0x2000_0000), `bl 0x909f8`, `blx 0xee0`,
//! `blx 0xed8`, SVC mode + stack, then `b 0x564` at 0x90c14 = C runtime (`__main`: scatter-load,
//! RTOS). We replace only that final `b 0x564` with `b <our entry>`, so PSRAM and clocks are
//! already configured when our code runs. (An earlier version replaced `blx 0xed0`, which skipped the
//! hardware init itself: PSRAM was unconfigured and the clock still at 26 MHz.)

pub const HOOK: usize = 0x90c14;
/// `b 0x564` (ARM, little endian)
const B_0X564: [u8; 4] = [0x52, 0xbe, 0xfd, 0xea];

pub fn patch(orig: &[u8], fw: &[u8], load_addr: usize) -> Result<Vec<u8>, String> {
    if orig.len() != 4 << 20 { return Err("expected a 4 MiB flash dump".into()); }
    if orig[HOOK..HOOK + 4] != B_0X564 {
        return Err(format!("unexpected bytes at {HOOK:#x}: this is not the Ergo E281 dump the hook was made for"));
    }
    if load_addr < 0xb0000 || load_addr + fw.len() > orig.len() {
        return Err("firmware must lie in flash above the vendor ps (>= 0xb0000)".into());
    }
    if load_addr % 4 != 0 { return Err("load address must be 4-byte aligned".into()); }
    let off = (load_addr as i64 - (HOOK as i64 + 8)) / 4;
    if !(-(1 << 23)..(1 << 23)).contains(&off) { return Err("entry out of branch range".into()); }
    let mut o = orig.to_vec();
    o[load_addr..load_addr + fw.len()].copy_from_slice(fw);
    let insn = 0xea00_0000u32 | (off as u32 & 0x00ff_ffff);
    o[HOOK..HOOK + 4].copy_from_slice(&insn.to_le_bytes());
    // With a start of its own none of the vendor's code runs: the reset handler jumps there. Same flash sector as HOOK; the first
    // sector, which the ROM checks, stays as it is.
    if let Some(boot) = own_start(fw) {
        if orig[RESET..RESET + 4] != RESET_ORIG {
            return Err(format!("unexpected bytes at {RESET:#x}: this is not the Ergo E281 dump the start was made for"));
        }
        if boot % 4 != 0 || !(load_addr..load_addr + fw.len()).contains(&boot) {
            return Err("the start address is not ARM code inside the firmware image".into());
        }
        let insn = 0xea00_0000u32 | ((boot - RESET - 8) / 4) as u32;
        o[RESET..RESET + 4].copy_from_slice(&insn.to_le_bytes());
    }
    Ok(o)
}

/// What the boot ROM wants to see at 0x20 before it starts the flash; it asks for nothing else.
const ROM_WORD: [u8; 4] = 0x3635_3632u32.to_le_bytes();
const SECTOR: usize = 0x1000;

/// Put the passport of a phone (`sc_hal::phone`) in its place in a firmware for `0x100000`. The image says at 0x30 where that is.
pub fn with_passport(fw: &[u8], passport: &[u32]) -> Result<Vec<u8>, String> {
    let at = fw.get(0x24..0x34).filter(|h| h[..4] == *b"BOOT").map(|h| u32::from_le_bytes(h[12..].try_into().unwrap()) as usize).and_then(|a| a.checked_sub(0x10_0000));
    let place = at.and_then(|a| Some(a..a.checked_add(sc_hal::phone::WORDS * 4)?)).filter(|r| fw.get(r.clone()).is_some_and(|b| b.iter().all(|b| *b == 0)));
    let place = place.ok_or("this firmware has no empty place for the passport of a phone")?;
    let mut o = fw.to_vec();
    o[place].chunks_exact_mut(4).zip(passport).for_each(|(b, w)| b.copy_from_slice(&w.to_le_bytes()));
    Ok(o)
}

/// Like [`patch`] for any phone: the first sector becomes ours, so the boot ROM comes straight to our start and not one instruction of the
/// vendor runs. Nothing is expected of the old software but that it is one. All outside of the first sector and the firmware stays.
pub fn standalone(orig: &[u8], fw: &[u8], load_addr: usize) -> Result<Vec<u8>, String> {
    if orig.len() < 4 << 20 || !orig.len().is_power_of_two() || orig[0x20..0x24] != ROM_WORD {
        return Err("expected a dump of the whole flash of an SC6531E phone".into());
    }
    if load_addr % SECTOR != 0 || load_addr < SECTOR || load_addr + fw.len() > orig.len() {
        return Err("the firmware must begin at a sector behind the first one, and fit".into());
    }
    let boot = own_start(fw).ok_or("this firmware has no start of its own")?;
    if boot % 4 != 0 || !(load_addr..load_addr + fw.len()).contains(&boot) {
        return Err("the start address is not ARM code inside the firmware image".into());
    }
    let mut o = orig.to_vec();
    o[..SECTOR].fill(0xff);
    // the ROM calls address 0 in ARM state; the other vectors are never used (irq.rs has its own), so they just stop
    o[..4].copy_from_slice(&(0xea00_0000u32 | ((boot - 8) / 4) as u32).to_le_bytes());
    o[4..0x20].chunks_exact_mut(4).for_each(|v| v.copy_from_slice(&0xeaff_fffeu32.to_le_bytes()));
    o[0x20..0x24].copy_from_slice(&ROM_WORD);
    o[0x24..0x2c].copy_from_slice(b"LOSOS\0\0\x01");
    o[load_addr..load_addr + fw.len()].copy_from_slice(fw);
    Ok(o)
}

/// The vendor's reset handler, where the vector at 0 leads: `ldr ip, [pc, #-352]`.
pub const RESET: usize = 0x90b34;
const RESET_ORIG: [u8; 4] = 0xe51f_c160u32.to_le_bytes();

/// Where a firmware says that its own start is (os/platform/sc6531/src/lib.rs, `_start`): "BOOT", then the address, or 0 for
/// one that wants the vendor's start first (bring-up, hooks).
const BOOT: usize = 0x24;

fn own_start(fw: &[u8]) -> Option<usize> {
    let word = |at: usize| fw.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    (word(BOOT)? == u32::from_le_bytes(*b"BOOT")).then(|| word(BOOT + 4)).flatten().filter(|&a| a != 0).map(|a| a as usize)
}

/// Vendor ADI write routine (ps.bin): `push {r3-r7,lr}; movs r6,r0; movs r7,r1; bl 0x15dd2`.
pub const ADI_WRITE: usize = 0xa532;
const ADI_WRITE_ORIG: [u8; 10] = [0xf8, 0xb5, 0x06, 0x00, 0x0f, 0x00, 0x0b, 0xf0, 0x4b, 0xfc];
/// The only free flash gap in the stock Ergo E281 dump (FF bytes), below the NV/FS tail at 0x3a8000.
pub const GAP: (usize, usize) = (0x3a38a0, 0x3a8000);

/// Build an image in which the vendor firmware boots normally and its ADI write routine detours through `stub`
/// (a Thumb function inside `fw`, loaded at `load_addr` in the free gap). Nothing else in the dump changes.
pub fn patch_adi_hook(orig: &[u8], fw: &[u8], load_addr: usize, stub: usize) -> Result<Vec<u8>, String> {
    if orig.len() != 4 << 20 { return Err("expected a 4 MiB flash dump".into()); }
    if orig[ADI_WRITE..ADI_WRITE + 10] != ADI_WRITE_ORIG {
        return Err(format!("unexpected bytes at {ADI_WRITE:#x}: this is not the Ergo E281 dump the ADI hook was made for"));
    }
    if load_addr < GAP.0 || load_addr + fw.len() > GAP.1 {
        return Err(format!("firmware ({} bytes at {load_addr:#x}) must fit the free flash gap {:#x}..{:#x}", fw.len(), GAP.0, GAP.1));
    }
    if orig[load_addr..load_addr + fw.len()].iter().any(|&b| b != 0xff) {
        return Err("the flash gap is not erased (0xff) in this dump".into());
    }
    if !(load_addr..load_addr + fw.len()).contains(&stub) { return Err("stub address is outside the firmware image".into()); }
    let mut o = orig.to_vec();
    o[load_addr..load_addr + fw.len()].copy_from_slice(fw);
    // a532: ldr r3,[pc,#4] ; a534: bx r3 ; a536: padding ; a538: .word stub|1   (r3 is caller-saved, so clobbering it is safe)
    o[ADI_WRITE..ADI_WRITE + 2].copy_from_slice(&[0x01, 0x4b]);
    o[ADI_WRITE + 2..ADI_WRITE + 4].copy_from_slice(&[0x18, 0x47]);
    o[ADI_WRITE + 4..ADI_WRITE + 6].copy_from_slice(&[0x00, 0x00]);
    o[ADI_WRITE + 6..ADI_WRITE + 10].copy_from_slice(&((stub as u32) | 1).to_le_bytes());
    Ok(o)
}
