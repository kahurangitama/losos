//! Stable OS <-> application ABI. `no_std`, no dependencies, no allocation.
//! Everything here is `repr(C)` or plain integers. Bump `ABI_VERSION` on breaking change.
#![no_std]
#[cfg(any(feature = "std", test))]
extern crate std;

pub mod ext;
pub mod header;
pub mod input;
pub mod lang;
pub mod sysapi;

pub use ext::*;
pub use header::*;
pub use input::*;
pub use lang::*;
pub use sysapi::*;

/// Current ABI version. Apps built for a different version are rejected.
pub const ABI_VERSION: u16 = 1;
