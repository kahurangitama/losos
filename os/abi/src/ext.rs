//! Extensions with code. Theirs is one entry, `ext_main`, which the OS calls with a request; between two calls they are not running
//! and must not count on their statics: the OS may load them anew.

/// What the OS asks a wallpaper extension (`Kind::Wallpaper`). Returns 1 if it was done, 0 if not.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WallpaperCall {
    /// `wallpaper::NAME` or `wallpaper::PAINT`.
    pub op: u32,
    /// Which of its wallpapers, from 0; they are the ones before the first without a name.
    pub index: u32,
    /// `NAME`: English, zero padded.
    pub name: [u8; 24],
    /// `PAINT`: base, shadow, body, accent and light as 0xRRGGBB, or `wallpaper::OWN` in the first for its own colours.
    pub colors: [u32; 5],
    /// Decides the shapes.
    pub seed: u32,
    /// Where the movement is, 0..=65535, all the way round.
    pub phase: u32,
    pub width: u32,
    pub height: u32,
    /// `width * height` RGB565 pixels.
    pub frame: *mut u16,
    /// Memory to work in, on 8 bytes, with any contents.
    pub work: *mut u8,
    pub work_len: u32,
}

pub mod wallpaper {
    pub const NAME: u32 = 0;
    pub const PAINT: u32 = 1;
    pub const OWN: u32 = u32::MAX;
}

/// The entry of an extension; the argument is a `WallpaperCall` for a wallpaper.
pub type ExtEntry = unsafe extern "C" fn(call: *mut core::ffi::c_void) -> i32;

/// What the OS asks a synthesizer (`Kind::Synth`). It keeps everything in the memory it is given, nothing in statics. Returns 0 or
/// more if it was done, else one of `synth::*`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SynthCall {
    /// `synth::OPEN` ...
    pub op: u32,
    /// The same with every call, on 32 bytes; `OPEN` finds any contents.
    pub memory: *mut u8,
    pub memory_len: u32,
    /// `synth::MUSIC` or `synth::EFFECT`.
    pub voice: u32,
    pub value: u32,
    /// `PLAY`: the MIDI file. It stays there while it is played.
    pub data: *const u8,
    pub data_len: u32,
    /// `RENDER`: mono samples to be written.
    pub pcm: *mut i16,
    pub pcm_len: u32,
    /// Resource 1 of the package, the samples: fill `len` bytes at `to` from `at` on. Not 0 = done.
    pub read: extern "C" fn(ctx: *mut core::ffi::c_void, at: u32, to: *mut u8, len: u32) -> i32,
    pub ctx: *mut core::ffi::c_void,
}

/// `SysApi::synth_*` and `SynthCall`.
pub mod synth {
    /// `value`: the sample rate.
    pub const OPEN: u32 = 0;
    /// `value`: flags. Returns the length in ms.
    pub const PLAY: u32 = 1;
    /// `value`: a MIDI message.
    pub const SEND: u32 = 2;
    /// `value`: percent.
    pub const VOLUME: u32 = 3;
    /// `value`: ms.
    pub const SEEK: u32 = 4;
    pub const POSITION: u32 = 5;
    pub const RENDER: u32 = 6;

    /// One piece at a time, up to 16 notes at once.
    pub const MUSIC: u32 = 0;
    /// Short pieces over the music, two at a time, up to 8 notes each. The notes of `synth_send` have its volume.
    pub const EFFECT: u32 = 1;

    /// Flag of `synth_play`: from the end to the start again, without a gap.
    pub const LOOP: u32 = 1;

    /// No synthesizer is installed (Caviar has it), or the OS is older than 0.9.6.
    pub const MISSING: i32 = -1;
    /// Not enough memory is left behind the app.
    pub const MEMORY: i32 = -2;
    /// The package cannot be read or is damaged.
    pub const DAMAGED: i32 = -3;
    /// A wrong argument, or not a rate of `AUDIO_RATES`.
    pub const ARGUMENT: i32 = -4;
    /// Not a MIDI file, or one with more than 32 tracks.
    pub const NOT_MIDI: i32 = -5;
    /// `synth_position`: nothing is played.
    pub const ENDED: i32 = -6;
}
