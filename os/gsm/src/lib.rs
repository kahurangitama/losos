//! GSM protocol core without hardware access: bytes in, bytes out, no allocation (docs/GSM.md).
#![no_std]
#[cfg(test)]
extern crate std;

pub mod loud;
pub mod atr;
pub mod bcd;
pub mod cc;
pub mod channel;
pub mod gmm;
pub mod slot;
pub mod gprs;
pub mod gsm7;
pub mod ip;
pub mod lapdm;
pub mod llc;
pub mod mm;
pub mod register;
pub mod relay;
pub mod rlc;
pub mod rr;
pub mod sim;
pub mod sm;
pub mod ss;
pub mod system;
pub mod t0;
pub mod tcp;
pub mod tpdu;
pub mod uplink;
