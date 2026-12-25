# System API Spec (LosOS Apps)

- **Target**: `.cvr` packages in `/apps` (FAT32 SD card); Rust `sc-sdk` (`os/sdk`); C ABI via `SysApi`.
- **Refs**: [CAVIAR.md](CAVIAR.md), [AUDIO.md](AUDIO.md), [UX.md](UX.md).

## 1. Quick Start & Layout
```rust
#![no_std]
use sc_sdk::*;

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, rgb(0, 0, 0));
    sys.text(8, 8, "Hello", rgb(255, 255, 255), rgb(0, 0, 0));
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT { break; }
    }
    0
}
