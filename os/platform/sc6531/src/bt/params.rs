//! E281 only. Read the handset's own NV records, never store an address in a build.
//! Stock PS 0x3bd7a..0x3c1ca. See tools/bt_params.py for the synthetic replay.
use super::rd;

fn record<const N: usize>(header: usize, id: u16) -> Option<[u8; N]> {
    if rd(header) != ((N as u32) << 16 | id as u32) {
        return None;
    }
    let mut bytes = [0; N];
    for (i, chunk) in bytes.chunks_exact_mut(4).enumerate() {
        chunk.copy_from_slice(&rd(header + 4 + i * 4).to_le_bytes());
    }
    Some(bytes)
}

pub(super) fn load(first_start: bool) -> Result<[u8; 272], u32> {
    let addr = record::<8>(0x003b_611c, 0x191).ok_or(1u32)?;
    if addr != record::<8>(0x003f_8c68, 0x191).ok_or(2u32)?
        || addr != record::<8>(0x003f_ed98, 0x191).ok_or(3u32)?
        || addr[..6] == [0; 6]
        || addr[..6] == [255; 6]
    {
        return Err(4);
    }
    let nv = record::<268>(0x003b_6240, 0x1ba).ok_or(5u32)?;
    if nv != record::<268>(0x003a_ea70, 0x1ba).ok_or(6u32)?
        || nv.iter().all(|&x| x == 0)
        || nv.iter().all(|&x| x == 255)
    {
        return Err(7);
    }
    // Only this SC6531EFM_AB board has been checked against the stock layout.
    if crate::hw::chip_id() != 0x6562_0001 {
        return Err(8);
    }
    let trim = crate::power::bt_trim().ok_or(9u32)?;
    let mut out = [0; 272];
    out[..244].copy_from_slice(&nv[..244]);
    out[76..82].copy_from_slice(&addr[..6]);
    // Stock PS 0x3c12e takes this flag from initialized RAM once per boot.
    out[244] = u8::from(first_start);
    out[248..252].copy_from_slice(&trim.to_le_bytes());
    out[256..270].copy_from_slice(&nv[252..266]);
    Ok(out)
}
