//! Stable OS <-> application ABI. `no_std`, no dependencies, no allocation.
//! Everything here is `repr(C)` or plain integers. Bump `ABI_VERSION` on breaking change.
#![no_std]

pub mod header;
pub mod sysapi;

pub use header::{AppHeader, HeaderError, FLAG_SIM_NATIVE, HEADER_SIZE, ICON_BYTES, ICON_SIZE, NAME_LEN};
pub use sysapi::*;

/// Current ABI version. Apps built for a different version are rejected.
pub const ABI_VERSION: u16 = 1;
