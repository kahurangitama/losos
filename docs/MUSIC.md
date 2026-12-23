# Music app

Plays music from the SD card. Source: `apps/music`.

## What it plays

| | Supported | Not supported |
|---|---|---|
| Audio | `.mp3`; `.m4a` / `.m4b` / `.mp4` with AAC; `.aac` (ADTS); `.wav` PCM 8/16/24/32-bit, mono or stereo | FLAC, OGG, ALAC, float WAV, more than 2 channels. HE-AAC plays without its high band (no SBR) |
| Tags | ID3v2.2 / 2.3 / 2.4, ID3v1, MP4 (iTunes) atoms, WAV INFO | |
| Album art | Embedded JPEG or PNG, else `cover` / `folder` / `front` `.jpg` or `.png` next to the track | Progressive JPEG, interlaced or 16-bit PNG |
| Playlists | `.m3u`, `.m3u8`; relative or absolute paths, `/` or `\` | Creating them on the phone (the OS cannot write files yet) |

Output is mono (the phone has one speaker). The system font is ASCII, so Cyrillic and accented text is shown transliterated.

Limits: 640 tracks, 48 playlists, folders 8 levels deep. `/apps`, `/roms` and dot-files are not scanned.

## Controls

| Key | Lists | Player |
|---|---|---|
| Up / Down | move | volume of the phone |
| Left / Right | switch Songs / Playlists / Queue | previous / next track |
| OK | play, or open a playlist | pause / resume |
| `4` / `6` | | seek 10 s back / forward |
| `*` | add song to queue | shuffle |
| `#` | rescan the card (Songs) | repeat: off / all / one |
| Left soft key | open the player | back to the list |
| Right soft key | back; exit from a top-level tab | back to the list |
| End | exit | exit |

Music keeps playing while you browse inside the app and stops when you leave it.

## How it is built

- Decoding: Helix MP3 and AAC (fixed point, no FPU needed) and TJpgDec, compiled with `arm-none-eabi-gcc` by
  `apps/music/build.rs` and linked into the app. Licenses in `apps/music/vendor/README.md`. PNG uses `miniz_oxide`.
- About 210 KB of code and 540 KB of RAM in total.
- Needs from the OS: the audio API with `AUDIO_RATES` up to 48 kHz and `dir_list_long` (long file names).
- Decoding MP3 or AAC in real time takes under 25 MIPS (measured by slowing down `sc6531efm`; playback starves at 16).

## Testing

- `cargo test -p app-music`: tags, transliteration, playlist paths.
- `cargo run -p app-music --release --example decode -- song.mp3 out.raw [seek_ms]`: run the app's decoder on the host;
  writes mono s16le and prints rate, duration and tags.
