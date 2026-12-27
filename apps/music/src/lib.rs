//! Music player: MP3, AAC (ADTS and M4A) and WAV from the SD card, with tags, album art and M3U playlists.
//! Decoding is done by vendored fixed-point C libraries (see `vendor/`), everything else is here.
#![cfg_attr(not(test), no_std)]

mod app;
pub mod cover;
pub mod decode;
mod library;
mod notes;
pub mod mp4;
pub mod playlist;
pub mod src;
pub mod tags;
pub mod text;
