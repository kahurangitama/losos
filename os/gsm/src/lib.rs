//! GSM protocol core without hardware access: bytes in, bytes out, no allocation (docs/GSM.md).
#![no_std]

pub mod atr;
pub mod bcd;
pub mod gsm7;
pub mod relay;
pub mod sim;
pub mod system;
pub mod t0;
pub mod tpdu;
