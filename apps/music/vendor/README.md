# Vendored C code

| Directory | What | From | License |
|---|---|---|---|
| `libhelix-mp3/` | RealNetworks Helix fixed-point MP3 decoder | <https://github.com/pschatzmann/arduino-libhelix> | RPSL 1.0 or RCSL (texts in the directory) |
| `libhelix-aac/` | RealNetworks Helix fixed-point AAC-LC decoder (built without SBR) | same | RPSL 1.0 or RCSL (see file headers) |
| `tjpgd/` | ChaN's TJpgDec R0.03, baseline JPEG decoder (one config change: `JD_FASTDECODE 1`) | <http://elm-chan.org/fsw/tjpgd/> | permissive, see the header of `tjpgd.c` |
| `utils/` | two headers the Helix sources include | arduino-libhelix | |

`glue/`, `compat/`, `include/` and `ConfigHelix.h` are ours: a bump allocator hookup, a flat JPEG interface, and the few
libc declarations needed to build freestanding.
