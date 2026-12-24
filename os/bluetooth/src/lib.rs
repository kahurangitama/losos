//! Bluetooth Classic source. Transport supplies ordered, complete L2CAP SDUs.
#![no_std]

pub mod a2dp;
pub mod avdtp;
pub mod avrcp;
pub mod hci;
pub mod inquiry;
pub mod opp;
pub mod sbc;
pub mod opp_client;
