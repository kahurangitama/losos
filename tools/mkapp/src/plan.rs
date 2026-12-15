//! Flash write planning: which 4 KB sectors differ between the stock dump and a patched image.
//! Nothing here talks to a device; it only produces ranges, range files and a checklist.

pub const SECTOR: usize = 0x1000;

/// Merged, 4 KB-aligned `(start, end)` ranges where `a` and `b` differ.
pub fn diff_ranges(a: &[u8], b: &[u8]) -> Result<Vec<(usize, usize)>, String> {
    if a.len() != b.len() {
        return Err(format!("size mismatch: {:#x} vs {:#x}", a.len(), b.len()));
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    for s in (0..a.len()).step_by(SECTOR) {
        let e = (s + SECTOR).min(a.len());
        if a[s..e] != b[s..e] {
            match out.last_mut() {
                Some(r) if r.1 == s => r.1 = e,
                _ => out.push((s, e)),
            }
        }
    }
    Ok(out)
}

/// Human-readable checklist for the ranges (no device access, no commands executed).
pub fn checklist(ranges: &[(usize, usize)], dir: &str) -> String {
    let mut s = String::new();
    let total: usize = ranges.iter().map(|r| r.1 - r.0).sum();
    s.push_str(&format!("{} range(s), {:#x} bytes to write:\n", ranges.len(), total));
    for &(a, b) in ranges {
        s.push_str(&format!("  {a:#08x}..{b:#08x} ({:#x} bytes)\n    new : {dir}/new_{a:06x}.bin\n    undo: {dir}/orig_{a:06x}.bin  (stock contents, for rollback)\n", b - a));
    }
    s.push_str("\nAfter writing, read the whole flash back and compare each range with the matching new_*.bin\n(e.g. `dd if=after.bin bs=4096 skip=$((0x90000/4096)) count=1 2>/dev/null | cmp - new_090000.bin`).\n");
    s.push_str("Keep ~/gigos/flash_kit/backup_phone.bin (verified full dump) until the phone boots the new image.\n");
    s
}
