//! Plain-language reading of the three CPU registers the UI benchmark shows.
//!
//! * clock select, `0x8b00004c` (SoC): bits 1:0 pick the ARM clock source from 26, 104, 208, 208 MHz (the table the LCD driver uses
//!   for its timing); bit 2 forces the AHB bus to 104 MHz; otherwise the bus runs at half the ARM clock.
//! * CP15 control register c1 (ARM926EJ-S): bit 0 MMU, bit 2 data cache, bit 3 write buffer, bit 12 instruction cache.
//! * CP15 cache type register c0 (ARM DDI 0198): bit 24 = separate instruction/data caches; each size field (bits 23:12 data,
//!   11:0 instruction) holds size (9:6, 0.5 KB << n), associativity (5:3, 2^n ways) and line length (1:0, 8 << n bytes).
use crate::draw::Text;
use core::fmt::Write;

fn on(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "OFF"
    }
}

fn cache_size(f: u32, t: &mut Text) {
    let kb2 = 1u32 << ((f >> 6) & 0xf); // half kilobytes
    let _ = if kb2 >= 2 { write!(t, "{} KB", kb2 / 2) } else { write!(t, "0.5 KB") };
}

/// The lines under the table: what the CPU runs at, what is switched on, and the raw values.
pub fn lines(cpu: [u32; 3], ram_ok: bool) -> [Text; 5] {
    let [clk, c1, ct] = cpu;
    let arm = [26, 104, 208, 208][(clk & 3) as usize];
    let ahb = if clk & 4 != 0 { 104 } else { arm / 2 };
    let mut l: [Text; 5] = core::array::from_fn(|_| Text::new());
    let _ = write!(l[0], "CPU {arm} MHz, bus {ahb} MHz");
    let _ = write!(l[1], "MMU {}, write buffer {}", on(c1 & 1 != 0), on(c1 & 8 != 0));
    let (d, i) = ((ct >> 12) & 0xfff, ct & 0xfff);
    if ct >> 24 & 1 != 0 {
        let _ = write!(l[2], "I-cache ");
        cache_size(i, &mut l[2]);
        let _ = write!(l[2], " {}, D-cache ", on(c1 & 0x1000 != 0));
        cache_size(d, &mut l[2]);
        let _ = write!(l[2], " {}", on(c1 & 4 != 0));
        let _ = write!(l[3], "{}-way, {}-byte lines", 1u32 << ((d >> 3) & 7), 8u32 << (d & 3));
    } else {
        let _ = write!(l[2], "Cache ");
        cache_size(d, &mut l[2]);
        let _ = write!(l[2], " (I {}, D {})", on(c1 & 0x1000 != 0), on(c1 & 4 != 0));
        let _ = write!(l[3], "{}-way, {}-byte lines", 1u32 << ((d >> 3) & 7), 8u32 << (d & 3));
    }
    let _ = write!(l[3], "; code in {}", if ram_ok { "RAM" } else { "flash, copy failed" });
    let _ = write!(l[4], "clk {clk:x}  cp15 {c1:x}  cache {ct:x}");
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_values_read_from_the_phone() {
        // photographed on the E281: clk 3, cp15 5107d, cache 1d112112, "ram ok"
        let l = lines([3, 0x5107d, 0x1d112112], true);
        assert_eq!(l[0].as_str(), "CPU 208 MHz, bus 104 MHz");
        assert_eq!(l[1].as_str(), "MMU on, write buffer on");
        assert_eq!(l[2].as_str(), "I-cache 8 KB on, D-cache 8 KB on");
        assert_eq!(l[3].as_str(), "4-way, 32-byte lines; code in RAM");
        assert_eq!(l[4].as_str(), "clk 3  cp15 5107d  cache 1d112112");
    }

    #[test]
    fn switched_off_parts_are_called_off() {
        let l = lines([0, 0x78, 0x1d112112], false);
        assert_eq!(l[0].as_str(), "CPU 26 MHz, bus 13 MHz");
        assert_eq!(l[1].as_str(), "MMU OFF, write buffer on");
        assert_eq!(l[2].as_str(), "I-cache 8 KB OFF, D-cache 8 KB OFF");
        assert!(l[3].as_str().ends_with("code in flash, copy failed"));
    }
}
