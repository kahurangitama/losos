//! Device entry for the `.app` build: only exists to make the linker produce an executable whose
//! entry symbol is `app_main` (defined in the library).
#![no_std]
#![no_main]
extern crate app_counter;
