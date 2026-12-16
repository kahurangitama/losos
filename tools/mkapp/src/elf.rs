//! ELF32-LE (ARM) -> flat app image + `R_ARM_RELATIVE` relocation table.
//! The app must be linked `-pie` (image base 0, vaddr = offset in the loaded image); only R_ARM_RELATIVE is accepted.

pub struct Image {
    pub bytes: Vec<u8>,   // file-backed part (multiple of 4)
    pub code_size: u32,   // end of the executable segment(s) (multiple of 4)
    pub mem_size: u32,    // incl. bss (multiple of 4)
    pub entry: u32,       // bit 0 = Thumb
    pub relocs: Vec<u32>, // offsets of words that need `+ load_base`
}

fn u16le(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u32).ok_or("truncated ELF".to_string())
}
fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])).ok_or("truncated ELF".to_string())
}

pub fn parse(e: &[u8]) -> Result<Image, String> {
    if e.get(..4) != Some(b"\x7fELF") || e[4] != 1 || e[5] != 1 {
        return Err("not a 32-bit little-endian ELF".into());
    }
    if u16le(e, 0x12)? != 40 {
        return Err("not an ARM ELF".into());
    }
    let entry = u32le(e, 0x18)?;
    let (phoff, phsz, phn) = (u32le(e, 0x1C)? as usize, u16le(e, 0x2A)? as usize, u16le(e, 0x2C)? as usize);
    let (shoff, shsz, shn) = (u32le(e, 0x20)? as usize, u16le(e, 0x2E)? as usize, u16le(e, 0x30)? as usize);

    let mut file_end = 0u32;
    let mut mem_end = 0u32;
    let mut loads = vec![];
    let mut code_end = 0u32;
    for i in 0..phn {
        let p = phoff + i * phsz;
        if u32le(e, p)? != 1 { continue; } // PT_LOAD
        let (off, va, fsz, msz) = (u32le(e, p + 4)?, u32le(e, p + 8)?, u32le(e, p + 16)?, u32le(e, p + 20)?);
        if u32le(e, p + 24)? & 1 != 0 { code_end = code_end.max(va + fsz); } // PF_X
        file_end = file_end.max(va + fsz);
        mem_end = mem_end.max(va + msz);
        loads.push((off, va, fsz));
    }
    if loads.is_empty() { return Err("no PT_LOAD segments".into()); }
    let al = |x: u32| (x + 3) & !3;
    let mut bytes = vec![0u8; al(file_end) as usize];
    for (off, va, fsz) in loads {
        let src = e.get(off as usize..(off + fsz) as usize).ok_or("segment outside file")?;
        bytes[va as usize..(va + fsz) as usize].copy_from_slice(src);
    }

    let mut relocs = vec![];
    for i in 0..shn {
        let s = shoff + i * shsz;
        if u32le(e, s + 4)? != 9 { continue; } // SHT_REL
        let (off, size) = (u32le(e, s + 16)? as usize, u32le(e, s + 20)? as usize);
        for r in 0..size / 8 {
            let (ro, info) = (u32le(e, off + r * 8)?, u32le(e, off + r * 8 + 4)?);
            if info & 0xff != 23 {
                return Err(format!("unsupported relocation type {} at {ro:#x} (only R_ARM_RELATIVE)", info & 0xff));
            }
            if ro % 4 != 0 || ro as usize + 4 > bytes.len() {
                return Err(format!("relocation at {ro:#x} outside image or unaligned"));
            }
            relocs.push(ro);
        }
    }
    relocs.sort_unstable();
    relocs.dedup();
    let code_size = al(code_end);
    if code_size == 0 { return Err("no executable PT_LOAD segment".into()); }
    if (entry & !1) >= code_size { return Err(format!("entry {entry:#x} is outside the code ({code_size:#x} bytes)")); }
    Ok(Image { bytes, code_size, mem_size: al(mem_end), entry, relocs })
}
