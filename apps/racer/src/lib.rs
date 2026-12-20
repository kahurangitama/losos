//! Arcade racer on the `sc-3d` engine: three laps of a closed circuit against three computer cars.
//!
//! Keys: Up (or 2) = gas, Down (or 8) = brake / reverse, Left/Right (or 4/6) = steer, OK = restart when the race is over,
//! Soft-L = render at 240x320 or 120x160 (upscaled), Soft-R = frame-rate readout, End = exit.
#![cfg_attr(not(test), no_std)]

mod game;
mod track;

use sc_3d::{engine_in, EngineSlot};
use sc_sdk::*;

struct Slot {
    engine: EngineSlot,
    game: game::Game,
}

static mut SLOT: core::mem::MaybeUninit<Slot> = core::mem::MaybeUninit::zeroed();

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, the only reference; an all-zero Slot is valid (integers only).
    let slot = unsafe { &mut *(&raw mut SLOT).cast::<Slot>() };
    let e = unsafe { engine_in(&raw mut slot.engine) };
    let g = &mut slot.game;
    e.init();
    g.build(e);
    g.reset();
    // start at half size: the frame rate is better and the picture still reads well
    e.set_size(true);

    let mut held = 0u32;
    let (mut hud_fps, mut restart) = (false, false);
    let start = sys.millis();
    let (mut last, mut fps_t, mut frames, mut fps10) = (start, start, 0u32, 0u32);
    loop {
        while let Some(ev) = sys.poll_event(0) {
            match ev.kind {
                EV_QUIT => return 0,
                EV_KEY_DOWN => match ev.key {
                    key::END => return 0,
                    key::OK => restart = true,
                    key::SOFT_L => {
                        let half = !e.is_half();
                        e.set_size(half);
                    }
                    key::SOFT_R => hud_fps = !hud_fps,
                    k if k < 32 => held |= 1 << k,
                    _ => {}
                },
                EV_KEY_UP if ev.key < 32 => held &= !(1 << ev.key),
                _ => {}
            }
        }
        let now = sys.millis();
        let dt = (now.wrapping_sub(last) as i32).clamp(1, 50);
        last = now;
        if restart {
            restart = false;
            if g.finished() {
                g.reset();
            }
        }
        g.update(game::Input::from_keys(held), dt, &e.trig);
        g.render(e);
        if hud_fps {
            let u = e.unit();
            let t = sc_3d::Txt::new().tenths(fps10).s(" FPS");
            e.text(2 * u, 23 * u, t.as_str(), u, 0xFFFF);
        }
        e.present(&sys);

        frames += 1;
        if now.wrapping_sub(fps_t) >= 1000 {
            fps10 = frames * 10_000 / now.wrapping_sub(fps_t);
            frames = 0;
            fps_t = now;
        }
    }
}
