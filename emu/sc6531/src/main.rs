mod cpu;
mod keymap;
mod kpd;
mod jpg;
mod jpg_tables;
mod i2c;
mod pad;
mod rtc;
mod lcd;
mod lzma;
mod sdhci;
mod sfc;
mod soc;
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let path = args.get(1).map(|s| s.as_str()).unwrap_or("firmware.bin");
    if args.get(1).map(|s| s.as_str()) == Some("--lzma-test") {
        let f = std::fs::read(&args[2]).unwrap();
        let off = usize::from_str_radix(&args[3], 16).unwrap();
        let out = lzma::decode_with_header(&f[off..off + 0x2000], 4096);
        std::fs::write(&args[4], &out).unwrap();
        eprintln!("decoded {} bytes", out.len());
        return;
    }
    let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1_000_000);
    if let Ok(t) = env::var("JPGTEST") {
        // JPGTEST=entropy.bin (raw SJPG payload) -> /tmp/jpgtest.ppm using w=240 h=320
        let d = std::fs::read(t).unwrap();
        let (ql, qc) = jpg::std_tables(env::var("JQ").ok().and_then(|v| v.parse().ok()).unwrap_or(70));
        let (y, cb, cr) = jpg::decode(&d, 240, 320, &ql, &qc);
        let mut rgb = vec![0u8; 240 * 320 * 3];
        for m in 0..(15 * 40) {
            let (mx, my) = (m % 15, m / 15);
            for yy in 0..8 { for xx in 0..16 {
                let yb = m * 128 + (xx / 8) * 64 + yy * 8 + xx % 8;
                let cidx = m * 64 + yy * 8 + xx / 2;
                let (yv, u, v) = (y[yb] as f32, cb[cidx] as f32 - 128.0, cr[cidx] as f32 - 128.0);
                let px = ((my * 8 + yy) * 240 + mx * 16 + xx) * 3;
                rgb[px] = (yv + 1.402 * v).clamp(0.0, 255.0) as u8;
                rgb[px + 1] = (yv - 0.344136 * u - 0.714136 * v).clamp(0.0, 255.0) as u8;
                rgb[px + 2] = (yv + 1.772 * u).clamp(0.0, 255.0) as u8;
            } }
        }
        let mut o = b"P6\n240 320\n255\n".to_vec();
        o.extend(rgb);
        std::fs::write("/tmp/jpgtest.ppm", o).unwrap();
        return;
    }
    let flash = std::fs::read(path).expect("read firmware");
    let keys = keymap::Keymap::load(&flash);
    eprintln!("keymap: {}: {}", keys.source, keys.describe());
    let soc = soc::Soc::new(flash);
    let mut cpu = cpu::Cpu::new(soc);
    if let Ok(d) = env::var("WDUMP") {
        cpu.watch_dump = d.split(',').map(|a| u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap()).collect();
    }
    if env::var("NO_GSM_STUB").is_err() && cpu.soc.read(0x5f6d8, 4) == 0x0005b57c && cpu.soc.read(0x5f6e2, 4) == 0xfc97f7b5 {
        // 0x5f6d8: MMI->PS notify to T_P_LAYER1 (GSM L1) that blocks on a DSP-driven reply; stub = return 0.
        cpu.hle_ret0.push(0x5f6d8);
        if env::var("JPG_WAIT").is_err() {
            // user code 0x08008840: wait for event 0x100 (image-decode done, set by an unmodelled ISR) with a 3 s timeout
            cpu.hle_skip.push((0x08008840, 0, 0x08008844));
        }
    }
    // 0x3634: RTOS assert wrapper (threadx_os.c). Queue-full on the MMI queue after unlock is non-fatal for us (no real L1/PS pacing).
    if env::var("NO_ASSERT_STUB").is_err() && cpu.soc.read(0x3634, 4) == 0x2300b510 && cpu.soc.read(0x3638, 4) == 0xf9c5f7fe {
        cpu.hle_ret0.push(0x3634);
    }
    if let Ok(d) = env::var("REGSET") {
        // REGSET=pc:reg:value,... (pc hex, reg decimal, value hex)
        for e in d.split(',') {
            let f: Vec<&str> = e.split(':').collect();
            cpu.regsets.push((u32::from_str_radix(f[0], 16).unwrap(), f[1].parse().unwrap(), u32::from_str_radix(f[2], 16).unwrap()));
        }
    }
    if let Ok(d) = env::var("POKE") {
        // POKE=pc:physaddr:byte,...  (hex)
        for e in d.split(',') {
            let f: Vec<u32> = e.split(':').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
            cpu.pokes.push((f[0], f[1], f[2]));
        }
    }
    if let Ok(t) = env::var("TIMLOG") { cpu.soc.timlog = true; cpu.soc.timlog_from = t.parse::<u64>().unwrap() * 1000; }
    if let Ok(b) = env::var("WATCH_BUDGET") { cpu.watch_budget = b.parse().unwrap(); }
    if let Ok(t) = env::var("WATCH_FROM_US") { cpu.watch_from_ns = t.parse::<u64>().unwrap() * 1000; }
    if let Ok(w) = env::var("WATCH") {
        cpu.watch = w.split(',').map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap()).collect();
    }
    if let Ok(w) = env::var("WWATCH") {
        cpu.soc.wwatch = w.split(',').map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap() & !3).collect();
    }
    if let Ok(w) = env::var("RING") {
        cpu.ring_on = true;
        cpu.ring_dump_at = w.split(',').map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).unwrap()).collect();
        cpu.watch_budget = 2;
    }
    if let Ok(f) = env::var("FUNCS") {
        // FUNCS=path/to/funcs.tsv[:budget]
        let (p, b) = f.split_once(':').unwrap_or((&f, "300"));
        for l in std::fs::read_to_string(p).unwrap().lines() {
            if let Some(a) = l.split('\t').next() {
                if let Ok(v) = u32::from_str_radix(a, 16) {
                    cpu.funcs.insert(v);
                }
            }
        }
        cpu.func_budget = b.parse().unwrap();
    }
    if let Ok(t) = env::var("MMIO_FROM") {
        cpu.soc.trace_from_us = t.parse().unwrap();
    }
    cpu.soc.log_mmio = true;
    cpu.trace = env::var("TRACE").is_ok();
    if let Ok(v) = env::var("PCFIRST") {
        cpu.first_from_ns = v.parse::<u64>().unwrap() * 1000;
    }
    if let Ok(v) = env::var("PCBP") {
        cpu.bp_log = v.split(',').filter_map(|x| u32::from_str_radix(x.trim_start_matches("0x"), 16).ok()).collect();
    }
    if let Ok(r) = env::var("MMIO") {
        // MMIO=lo-hi[:budget] (hex)
        let (rng, bud) = r.split_once(':').unwrap_or((&r, "2000"));
        let (lo, hi) = rng.split_once('-').unwrap();
        cpu.soc.trace_range = Some((u32::from_str_radix(lo, 16).unwrap(), u32::from_str_radix(hi, 16).unwrap()));
        cpu.soc.trace_budget = bud.parse().unwrap();
    }
    cpu.soc.log_mmio = env::var("QUIET").is_err();
    cpu.soc.i2c.log = env::var("I2CLOG").is_ok();
    let mut hist: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let trace_at: Option<u64> = env::var("TRACE_AT").ok().and_then(|s| s.parse().ok());
    // KEYS=key:press_us:hold_us,...  scripted key presses (key = OK, K5, 0x2f or an E281 index, see Keymap::parse)
    let mut sched: Vec<(u64, keymap::Pos, bool)> = Vec::new();
    if let Ok(k) = env::var("KEYS") {
        for e in k.split(',') {
            let (key, times) = e.split_once(':').expect("KEYS=key:press_us:hold_us");
            let pos = keys.parse(key).unwrap_or_else(|m| { eprintln!("KEYS: {m}"); std::process::exit(2) });
            let t: Vec<u64> = times.split(':').map(|x| x.parse().unwrap()).collect();
            sched.push((t[0], pos, true));
            sched.push((t[0] + t[1], pos, false));
        }
        sched.sort();
    }
    let mut done = 0;
    if env::var("GUI").is_ok() {
        use minifb::{Key, Window, WindowOptions};
        let sc: usize = env::var("SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        let mut win = Window::new("SC6531E", lcd::W * sc, lcd::H * sc + pad::H, WindowOptions::default()).expect("window");
        let ph = pad::H;
        let lh = lcd::H * sc;
        win.set_target_fps(60);
        let mut held: Vec<keymap::Pos> = Vec::new();
        let mut buf = vec![0u32; lcd::W * sc * (lcd::H * sc + ph)];
        let mut mouse_key: Option<keymap::Pos> = None;
        let speed: f64 = env::var("SPEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let boot_ns: u64 = env::var("BOOT_MS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(20_000) * 1_000_000;
        let mut frame = 0u64;
        let mut base: Option<(u64, std::time::Instant)> = None;
        while win.is_open() && !win.is_key_down(Key::Escape) && done < n {
            // run at boot speed until the UI is up, then pace virtual time to wall-clock (SPEED=n, default 1)
            if cpu.soc.time_ns >= boot_ns {
                let (bv, bw) = *base.get_or_insert((cpu.soc.time_ns, std::time::Instant::now()));
                cpu.pace_limit_ns = bv + (bw.elapsed().as_nanos() as f64 * speed) as u64;
            }
            done += cpu.run(1_000_000);
            if env::var("PACELOG").is_ok() && frame % 60 == 0 { eprintln!("frame {} virt={}ms", frame, cpu.soc.time_ns / 1_000_000); }
            frame += 1;
            for &(key, code) in PC_KEYS {
                let Some(pos) = keys.pos(code) else { continue };
                let down = win.is_key_down(key);
                let was = held.contains(&pos);
                if down && !was { cpu.soc.kpd.press(pos); held.push(pos); }
                if !down && was { cpu.soc.kpd.release(pos); held.retain(|&x| x != pos); }
            }
            let mk = if win.get_mouse_down(minifb::MouseButton::Left) {
                win.get_mouse_pos(minifb::MouseMode::Discard).and_then(|(mx, my)| pad::hit(mx as usize, my as usize, lh, lcd::W * sc, &keys))
            } else { None };
            if mk != mouse_key {
                if let Some(i) = mouse_key { if !held.contains(&i) { cpu.soc.kpd.release(i); } }
                if let Some(i) = mk { cpu.soc.kpd.press(i); }
                mouse_key = mk;
            }
            for y in 0..lcd::H * sc {
                for x in 0..lcd::W * sc {
                    let px = cpu.soc.lcd.fb[(y / sc) * lcd::W + x / sc];
                    let (r, g, b) = (((px >> 11) & 31) as u32, ((px >> 5) & 63) as u32, (px & 31) as u32);
                    buf[y * lcd::W * sc + x] = (r * 255 / 31) << 16 | (g * 255 / 63) << 8 | (b * 255 / 31);
                }
            }
            pad::draw(&mut buf, lcd::W * sc, lh, &held, mouse_key, &keys);
            win.update_with_buffer(&buf, lcd::W * sc, lh + ph).unwrap();
        }
    }
    let stop_us: u64 = env::var("STOP_US").ok().and_then(|v| v.parse().ok()).unwrap_or(u64::MAX);
    while done < n && cpu.soc.time_ns / 1000 < stop_us {
        if let Some(t) = trace_at {
            if done >= t {
                cpu.trace = true;
            }
        }
        done += cpu.run(997);
        while let Some(&(t, i, down)) = sched.first() {
            if cpu.soc.time_ns / 1000 < t { break; }
            if down { cpu.soc.kpd.press(i) } else { cpu.soc.kpd.release(i) }
            sched.remove(0);
        }
        *hist.entry(cpu.r[15]).or_insert(0) += 1;
    }
    let mut h: Vec<_> = hist.into_iter().collect();
    h.sort_by(|a, b| b.1.cmp(&a.1));
    for (pc, c) in h.iter().take(env::var("HOTN").ok().and_then(|v| v.parse().ok()).unwrap_or(12)) {
        eprintln!("hot {:08x} {}", pc, c);
    }
    eprintln!("pc={:08x} icount={} t={}ms cpsr={:08x}", cpu.r[15], cpu.icount, cpu.soc.time_ns / 1_000_000, cpu.cpsr);
    eprintln!("r0-r12: {:08x?}", &cpu.r[..13]);
    eprintln!("sp={:08x} lr={:08x}", cpu.r[13], cpu.r[14]);
    {
        let sp = cpu.r[13];
        let mut v = Vec::new();
        for i in 0..96u32 {
            if let Some(w) = cpu.peek32(sp + i * 4) {
                let a = w & !1;
                let ok = (w & 1 == 1 && a >= 0x40 && a < 0xb0000) || (w & 3 == 0 && w >= 0x40 && w < 0xb0000 && false) || (w >= 0x08000000 && w < 0x08400000 && w & 1 == 1);
                if ok {
                    v.push(format!("{:x}", w));
                }
            }
        }
        eprintln!("stack-ret: {}", v.join(" "));
    }
    if let Ok(v) = env::var("FINDW") {
        let t = u32::from_str_radix(&v, 16).unwrap();
        let ps = &cpu.soc.psram;
        for i in (0..ps.len() - 4).step_by(4) {
            if u32::from_le_bytes(ps[i..i + 4].try_into().unwrap()) == t {
                let v: Vec<String> = (0..24).map(|k| format!("{:08x}", u32::from_le_bytes(ps[(i + k * 4).min(ps.len() - 4)..(i + k * 4).min(ps.len() - 4) + 4].try_into().unwrap()))).collect();
                eprintln!("@{:08x}: {}", 0x04000000 + i, v.join(" "));
            }
        }
    }
    if env::var("THRD").is_ok() {
        let ps = &cpu.soc.psram;
        for i in (0..ps.len() - 0x100).step_by(4) {
            let g = |o: usize| u32::from_le_bytes(ps[i + o..i + o + 4].try_into().unwrap());
            if g(0) == 0x54485244 && g(0x60) == 0x17871 {
                let np = g(4); let nm = if np >= 0x04000000 && ((np-0x04000000) as usize) < ps.len()-32 { let o=(np-0x04000000) as usize; String::from_utf8_lossy(&ps[o..o+16]).split('\0').next().unwrap().to_string() } else { String::new() };
                eprintln!("THRD@{:08x} {} prio={:02x} state={} susp_obj={:08x} sp={:08x}", 0x04000000 + i, nm, g(0x2c), g(0x30), g(0x78), g(8));
            }
        }
    }
    if env::var("TXDUMP").is_ok() {
        // custom RTOS TCBs: [0]=name ptr ("T_*"/others), [4]=prio, [8]=state
        let ps = cpu.soc.psram.clone();
        for i in (0..ps.len() - 64).step_by(4) {
            let w = u32::from_le_bytes(ps[i..i + 4].try_into().unwrap());
            if !(0x1000..0x0a6d3c).contains(&w) && !(0x08000000..0x08400000).contains(&w) { continue; }
            let prio = u32::from_le_bytes(ps[i + 4..i + 8].try_into().unwrap());
            if prio > 0xff { continue; }
            let mut nm = String::new();
            for k in 0..24u32 {
                let b = cpu.peek32((w + k) & !3).map(|x| (x >> (8 * ((w + k) & 3))) as u8).unwrap_or(0);
                if b == 0 { break; }
                nm.push(if (32..127).contains(&b) { b as char } else { '?' });
            }
            if (nm.starts_with("T_") || nm.starts_with("MMI") || nm.starts_with("Thread")) && nm.len() > 3 {
                let g = |o: usize| u32::from_le_bytes(ps[i + o..i + o + 4].try_into().unwrap());
                eprintln!("TCB@{:08x} {:<22} prio={:02x} st={:x} w8={:x} wc={:x} w10={:x} w14={:x}", 0x04000000 + i, nm, prio, g(8), g(12), g(16), g(20), g(24));
            }
        }
    }
    eprintln!("cp15 c1={:08x} ttb={:08x} dacr={:08x}", cpu.c1, cpu.ttb, cpu.dacr);
    eprintln!("intc0 en={:08x} intc1 en={:08x}", cpu.soc.intc[0].irq_en, cpu.soc.intc[1].irq_en);
    eprintln!("irq={} fiq={} blits={} lcd_px_writes={} lcd_on={}", cpu.n_irq, cpu.n_fiq, cpu.soc.blits, cpu.soc.lcd.writes, cpu.soc.lcd.display_on);
    if let Ok(path) = env::var("SHOT") {
        // dump LCD framebuffer as binary PPM
        let mut out = format!("P6\n{} {}\n255\n", lcd::W, lcd::H).into_bytes();
        for &px in &cpu.soc.lcd.fb {
            let (r, g, b) = ((px >> 11) & 31, (px >> 5) & 63, px & 31);
            out.extend_from_slice(&[(r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8]);
        }
        std::fs::write(&path, out).unwrap();
    }
    if let Ok(d) = env::var("DUMPFILE") {
        // DUMPFILE=va:len:path (hex va/len): raw virtual-memory dump (demand-paged user code must have run)
        let f: Vec<&str> = d.splitn(3, ':').collect();
        let a = u32::from_str_radix(f[0], 16).unwrap();
        let l = u32::from_str_radix(f[1], 16).unwrap();
        let mut v = Vec::new();
        for i in (0..l).step_by(4) { v.extend_from_slice(&cpu.peek32(a + i).unwrap_or(0).to_le_bytes()); }
        std::fs::write(f[2], v).unwrap();
    }
    if let Ok(d) = env::var("SCAN") {
        // SCAN=addr:bytes  -> nonzero-word count and first 8 nonzero words with offsets
        let (a, l) = d.split_once(':').unwrap();
        let a = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        let l = u32::from_str_radix(l.trim_start_matches("0x"), 16).unwrap();
        let mut n = 0;
        let mut first = Vec::new();
        for i in (0..l).step_by(4) {
            let v = cpu.peek32(a + i).unwrap_or(0);
            if v != 0 { n += 1; if first.len() < 8 { first.push(format!("+{:x}={:08x}", i, v)); } }
        }
        eprintln!("[scan {:08x}+{:x}] nonzero words={} {}", a, l, n, first.join(" "));
    }
    if let Ok(d) = env::var("DUMP") {
        for a in d.split(',') {
            let a = u32::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
            let v: Vec<String> = (0..8).map(|i| cpu.peek32(a + i * 4).map_or("--------".to_string(), |v| format!("{:08x}", v))).collect();
            eprintln!("[{:08x}] {}", a, v.join(" "));
        }
    }
}

use minifb::Key;
/// PC key -> firmware key code (the position comes from the loaded firmware, see keymap.rs)
const PC_KEYS: &[(Key, u16)] = &[
    (Key::Key1, b'1' as u16), (Key::Key2, b'2' as u16), (Key::Key3, b'3' as u16),
    (Key::Key4, b'4' as u16), (Key::Key5, b'5' as u16), (Key::Key6, b'6' as u16),
    (Key::Key7, b'7' as u16), (Key::Key8, b'8' as u16), (Key::Key9, b'9' as u16),
    (Key::A, b'*' as u16), (Key::Key0, b'0' as u16), (Key::S, b'#' as u16),
    (Key::Z, keymap::SOFT_L), (Key::X, keymap::SOFT_R), (Key::Enter, keymap::OK),
    (Key::Up, keymap::UP), (Key::Down, keymap::DOWN), (Key::Left, keymap::LEFT), (Key::Right, keymap::RIGHT),
    (Key::C, keymap::CALL), (Key::V, keymap::EXT_A), (Key::B, keymap::EXT_B),
];
