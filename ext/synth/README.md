# Music synthesizer

`engine` is losos-audio 0.6.0, reduced to its sampled sound; the samples come from a `Bank` in memory instead of a static array. `src/lib.rs` makes the extension of it (`sc_abi::SynthCall`). Its test compares the sound with the check sum of the original project.

`samples.pcm` (8 bit, 16 kHz) and `engine/src/midi/sample_data.rs` are made from the SoundFont TimGM6mb.sf2 by Tim Brechbill (2004) and David Bolton (2010), under the GNU GPL version 2: see `licence`. The SoundFont and the script that converts it (`scripts/build_sample_bank.py`) are in the losos-audio archive.
