---
source_path: none (written with the code)
status: active
---

# Music synthesizer (needs OS 0.9.6)

## Scope & Layer

- `OS_CORE`. Extension of kind 4 `synth` (`ext/synth`, id `com.sc6531e.synth`): General MIDI, 128 instruments and drums, mono, 8 bit samples at 16 kHz. Users: the Music app (`.mid`, `.midi`, `.kar`), games, the ringtone and the message tone.

## Contracts

- **Package**: code (67 KB in memory) and resource 1 = `samples.pcm` (1.3 MB), which stays on the card: only the sounds a piece needs are read, when it starts.
- **Memory**: code + 288 KB (state 12 KB, the rest sounds; at least 64 KB), all in the arena. For an app: behind its BSS, given back by `synth_close` and at exit. For a tone of the phone: at the end of the arena, with 64 KB for the file; `storage_and_scratch` gives only what is before it. `run_app` and a new wallpaper engine end a tone.
- **Extension call**: `ext_main(*mut SynthCall)`; state only in `memory`, no statics. Reads its samples through `read`.
- **`SysApi::synth_*`**: `open(rate)`, `close`, `play(voice, data, len, flags)`, `send(message)`, `volume(voice, percent)`, `seek(voice, ms)`, `position(voice)`, `render(pcm, count)`. No permission. Codes `synth::*`; `MISSING` = no extension: an app must go on without music.
- **Voices**: `MUSIC` one piece, 16 notes at once; `EFFECT` two pieces over it, 8 notes each; notes of `send` on channels of their own with the volume of the effects. `LOOP` starts again without a gap.
- **Level**: four times what the engine gives, held under a peak of 29,000 (`LOUDER`, `CEILING`); the mixer of the system does the rest (`MIXER.ai.md`).
- **Files**: SMF 0, 1, 2 (first pattern), at most 32 tracks. `data` must stay unchanged while it plays (`sc_sdk::synth::Synth` holds the borrow).
- **SDK**: `sc_sdk::synth::Synth` = synthesizer and output: `open`, `music`, `effect`, `send`, `volume`, `pump`. An app that mixes sounds of its own takes `render` and `audio_write`.
- **Tones** (Settings > Sound): files up to 64 KB from anywhere on the card, listed when the page opens. Kept as paths behind the permissions in the settings. A tone rests selected for 0.5 s = it is heard; a message tone and a trial end after 10 s. Missing, damaged or no extension = the built-in tune.
- **Scores**: `tools/score.rs` makes MIDI files of text scores in the `build.rs` of an app; example `apps/kingdoms/music`.

## Entrypoints & Refs

- Extension -> `ext/synth/src/lib.rs`; engine (losos-audio 0.6.0, samples from a `Bank`) -> `ext/synth/engine`
- Kernel -> `os/kernel/src/synth.rs`; ABI -> `os/abi/src/ext.rs`, `sysapi.rs`; SDK -> `os/sdk/src/synth.rs`
- Examples -> `apps/kingdoms/src/{lib,shell,sound}.rs`, `apps/music/src/notes.rs`
- To listen: `MIDI=folder cargo test --release -p ext-synth wav -- --nocapture` writes a WAV beside every MIDI file and prints its level

## Hard Constraints

- Call `pump` every 80 ms or oftener, also in long work: the output queues 150 ms. `soc:sc6531e` An app that calculates longer passes a callback through its work (`Scene::update_with`, `Game::end_turn_with` in Tiny Kingdoms).
- The samples are under GPL-2 (`ext/synth/licence`): with the package goes the offer of their source.
- `engine/tests/fingerprint.rs` proves that the sound is that of the original; run it after any change of the engine.

## Verified

- Host tests and ARM code in the emulator with a model of the sound DMA (kept outside the repository): same samples as on the host. Tiny Kingdoms takes about 16 million instructions a second for its music.
- `[PENDING]` On the phone: sound, load, start while the network rings.
