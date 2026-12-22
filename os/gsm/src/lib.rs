//! GSM protocol core without hardware access: bytes in, bytes out, no allocation (docs/GSM.md).
#![no_std]
#[cfg(test)]
extern crate std;

pub mod atr;
pub mod bcd;
pub mod channel;
pub mod gsm7;
pub mod lapdm;
pub mod mm;
pub mod register;
pub mod relay;
pub mod rr;
pub mod sim;
pub mod system;
pub mod t0;
pub mod tpdu;
pub mod uplink;
