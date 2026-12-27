---
source_path: none (written with the code)
status: active
---

# Mixer: one scale of loudness (OS 0.9.6)

## Contracts

- **Levels**: 0 = silence, 1..=16, 2 dB a step (`sc_hal::mixer`), kept in `Shell::mixer`: programs and the radio; calls and messages that come in; the voice in a call. Settings > Sound > Mixer; programs also with `*` + Up/Down, in the control panel and in apps (`SysApi::mixer_level`).
- **Profiles** change only the second: Quiet 8 dB less, Silent none. Programs keep theirs.
- **Leveler** (`Leveler`, between the kernel and the output): every source is brought to a mean magnitude of 5,400, by at most +12 and -6 dB, over seconds, so that music keeps its quiet parts; nothing over 30,000. Pauses teach it nothing. Anew with every `audio_open`. Apps must not level by themselves.
- **Radio**: its sound does not pass the ARM, so the level is the side tone gain, the same dB. Not leveled.
- **Voice**: the DSP has nine steps; `call_volume` and `call_level` translate. A change in a call at the ear is kept. The loudspeaker in a call still begins at the quietest.
- **Way out** (`set_way`, `os/platform/sc6531/src/audio.rs`), for programs, radio and ringer alike, looked at twice a second: headset, else loudspeaker, else (loudspeaker switched off on the tests page) earpiece.
- **Saves from before**: at most level 8, ring at most 10, loudspeaker on.

## Hard Constraints

- The loudspeaker's analog gain (`T_GAIN[2]`) is 1 of 3. 3 would add 4.5 dB; the development phone's speaker was damaged once: raise it only step by step with somebody listening.
- The network job no longer waits for the amplifier to be off: it did, and with the loudspeaker on no call would have been answered while music played.

## Verified

- Host tests; analog gains measured on the phone.
- `[PENDING]` By ear: programs, radio and ringing against each other; a headset; an incoming call while music plays; the radio's limiter at full scale.
