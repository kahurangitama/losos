//! Patch a stock SC6531E flash dump so that, after the vendor's hardware init (ADI/pins, clocks,
//! PSRAM controller, boot stages), control goes to our firmware instead of the vendor RTOS.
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
    Ok(o)
}
