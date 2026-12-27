//! USB lab boot window. The ROM download protocol is never involved.
use super::*;
use sc_ramboot::{Action, Receiver, BASE, CAPACITY};

/// # Safety
/// Call once from the resident NOR image, IRQ/FIQ masked, before any DMA and before anything else uses `arena`: the image is received
/// there and copied to where it runs, over this firmware, only when it is accepted.
pub unsafe fn ram_boot(arena: &'static mut [u32]) {
    let dst = arena.as_mut_ptr() as *mut u8;
    assert!(arena.len() * 4 >= CAPACITY);
    core::ptr::write_bytes(dst, 0, CAPACITY);
    let buf = core::slice::from_raw_parts_mut(dst, CAPACITY);
    let mut usb = debug::Console::default();
    usb.initialize();
    let Some(mut rx) = Receiver::new(buf, RAM_PUBLIC, millis()) else {
        return;
    };
    let mut boot = None;
    while !rx.expired(millis()) {
        usb.initialize();
        let Some((frame, n)) = usb.receive() else {
            continue;
        };
        let mut ack = [0; PKT];
        ack[..8].copy_from_slice(&frame[..8]);
        let result = rx.accept(&frame[..n], millis());
        match result {
            Ok(Action::Continue) => {}
            Ok(Action::Boot(len)) => {
                if crate::watchdog::arm_debug_reset() {
                    boot = Some(len);
                } else {
                    ack[8] = 7;
                }
            }
            Err(code) => ack[8] = code,
        }
        if !ep3_send(&ack) {
            if boot.is_some() {
                crate::watchdog::set_enabled(false);
            }
            boot = None;
            break;
        }
        if boot.is_some() || ack[8] != 0 {
            break;
        }
    }
    // Flush endpoint FIFOs and disconnect. The regular console re-enables USB.
    w(USB_CTRL, r(USB_CTRL) & !1);
    w(ENDP_RST, 0xfff);
    w(ENDP_RST, 0);
    delay_ms(150);
    if let Some(len) = boot {
        crate::cpu::launch(core::slice::from_raw_parts(dst, len), BASE);
    }
}
