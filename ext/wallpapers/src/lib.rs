//! Computed wallpapers as an extension of the system: the shell asks for names and frames (`sc_abi::WallpaperCall`).
#![no_std]
#[cfg(feature = "device")]
extern crate sc_sdk; // the panic handler
use losos_wallpaper::{Config, Palette, Renderer, Style, Work};
use sc_abi::{wallpaper, WallpaperCall};

const NAMES: [&str; Style::ALL.len()] = ["Aurora", "Ocean", "Plasma", "Orbs", "Crystal"];

/// # Safety
/// `call` is null or points to a `WallpaperCall` whose memory is as it says.
#[cfg_attr(feature = "device", no_mangle)]
pub unsafe extern "C" fn ext_main(call: *mut core::ffi::c_void) -> i32 {
    let Some(call) = (call as *mut WallpaperCall).as_mut() else { return 0 };
    let i = call.index as usize;
    match call.op {
        wallpaper::NAME => {
            let Some(name) = NAMES.get(i) else { return 0 };
            call.name = [0; 24];
            call.name[..name.len()].copy_from_slice(name.as_bytes());
            1
        }
        wallpaper::PAINT => {
            let (Some(&style), false) = (Style::ALL.get(i), call.frame.is_null() || call.work.is_null()) else { return 0 };
            let (w, h) = (call.width as usize, call.height as usize);
            let frame = core::slice::from_raw_parts_mut(call.frame, w * h);
            let work = core::slice::from_raw_parts_mut(call.work, call.work_len as usize);
            paint(style, call, w, h, frame, work).is_some() as i32
        }
        _ => 0,
    }
}

fn paint(style: Style, call: &WallpaperCall, w: usize, h: usize, frame: &mut [u16], work: &mut [u8]) -> Option<()> {
    let mut config = Config::new(style, call.seed);
    if call.colors[0] != wallpaper::OWN {
        let [base, shadow, body, accent, light] = call.colors.map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        config.palette = Palette::new(base, shadow, body, accent, light);
    }
    let mut renderer = Renderer::new(config, w, h).ok()?;
    renderer.set_phase(call.phase as u16);
    // SAFETY: `Work` is only integers, valid for any contents; `align_to_mut` takes care of the alignment.
    let (_, work, _) = unsafe { work.align_to_mut::<Work>() };
    renderer.frame565(work.first_mut()?, frame).ok()
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    fn call(op: u32, index: u32) -> WallpaperCall {
        WallpaperCall { op, index, name: [0; 24], colors: [wallpaper::OWN; 5], seed: 7, phase: 0x8000, width: 240, height: 320, frame: core::ptr::null_mut(), work: core::ptr::null_mut(), work_len: 0 }
    }
    fn ask(c: &mut WallpaperCall) -> i32 {
        unsafe { ext_main(c as *mut WallpaperCall as *mut core::ffi::c_void) }
    }

    #[test]
    fn names_end_and_every_style_paints() {
        for i in 0..NAMES.len() as u32 {
            let mut c = call(wallpaper::NAME, i);
            assert_eq!(ask(&mut c), 1);
            assert!(c.name.starts_with(NAMES[i as usize].as_bytes()));
        }
        assert_eq!(ask(&mut call(wallpaper::NAME, NAMES.len() as u32)), 0);
        let (mut frame, mut work) = (vec![0u16; 240 * 320], vec![0xffu8; 65536]);
        let mut paint = |i, colors: [u32; 5]| {
            frame.fill(0);
            let mut c = WallpaperCall { colors, frame: frame.as_mut_ptr(), work: work[1..].as_mut_ptr(), work_len: 65535, ..call(wallpaper::PAINT, i) };
            assert_eq!(ask(&mut c), 1);
            assert!(frame.iter().filter(|&&p| p != 0).count() > 240 * 320 / 2);
            frame.clone()
        };
        for i in 0..NAMES.len() as u32 {
            let own = paint(i, [wallpaper::OWN; 5]);
            assert!(own != paint(i, [0x190802, 0x551a6f, 0xcc306c, 0xff7143, 0xffe099]));
        }
        assert_eq!(ask(&mut call(wallpaper::PAINT, 0)), 0, "no memory");
        assert_eq!(ask(&mut call(9, 0)), 0);
        assert_eq!(unsafe { ext_main(core::ptr::null_mut()) }, 0);
    }
}
