pub mod elf;
pub mod fatimg;
pub mod flash;
pub mod pinmap;
pub mod plan;

use sc_abi::{AppHeader, FLAG_SIM_NATIVE, HEADER_SIZE, ICON_BYTES, ICON_SIZE, NAME_LEN};

/// Parse a 24x24 text-art icon ('#' = set pixel) into 1bpp MSB-first bytes.
pub fn parse_icon(txt: &str) -> Result<[u8; ICON_BYTES], String> {
    let lines: Vec<&str> = txt.lines().collect();
    if lines.len() != ICON_SIZE {
        return Err(format!("icon must have {ICON_SIZE} lines, has {}", lines.len()));
    }
    let mut out = [0u8; ICON_BYTES];
    for (r, l) in lines.iter().enumerate() {
        if l.chars().count() != ICON_SIZE {
            return Err(format!("icon line {} must be {ICON_SIZE} chars", r + 1));
        }
        for (c, ch) in l.chars().enumerate() {
            if ch == '#' {
                out[r * ICON_SIZE / 8 + c / 8] |= 0x80 >> (c % 8);
            }
        }
    }
    Ok(out)
}

pub fn name_bytes(name: &str) -> Result<[u8; NAME_LEN], String> {
    if name.len() >= NAME_LEN {
        return Err(format!("name must be < {NAME_LEN} bytes"));
    }
    let mut n = [0u8; NAME_LEN];
    n[..name.len()].copy_from_slice(name.as_bytes());
    Ok(n)
}

fn header(name: &str, icon: [u8; ICON_BYTES], flags: u32, image: u32, mem: u32, entry: u32, relocs: u32) -> Result<[u8; HEADER_SIZE], String> {
    let h = AppHeader {
        abi_version: sc_abi::ABI_VERSION,
        flags,
        image_size: image,
        mem_size: mem,
        entry_offset: entry,
        reloc_count: relocs,
        name: name_bytes(name)?,
        icon,
    };
    let mut b = [0u8; HEADER_SIZE];
    h.write(&mut b);
    Ok(b)
}

/// Header-only app for the simulator; `index` selects a host-native entry.
pub fn sim_app(name: &str, icon: [u8; ICON_BYTES], index: u32) -> Result<Vec<u8>, String> {
    Ok(header(name, icon, FLAG_SIM_NATIVE, 0, 0, index, 0)?.to_vec())
}

/// Package a linked ARM ELF (see `elf::parse`) as a real `.app`.
pub fn elf_app(name: &str, icon: [u8; ICON_BYTES], elf_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = elf::parse(elf_bytes)?;
    let mut out = header(name, icon, 0, img.bytes.len() as u32, img.mem_size, img.entry, img.relocs.len() as u32)?.to_vec();
    out.extend_from_slice(&img.bytes);
    for r in &img.relocs {
        out.extend_from_slice(&r.to_le_bytes());
    }
    Ok(out)
}
