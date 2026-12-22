# Vendored C code

| Directory | What | From | License |
|---|---|---|---|
| `shine/` | fixed-point MP3 encoder | <https://github.com/toots/shine> at `bc6e1899a170` | LGPL v2 (`shine/COPYING`) |

The only change in `shine/` is in `psy_tables.h`; its x86 and ARM (NEON) kernels are left out. `glue/` and `include/` are ours:
a bump allocator and the few libc declarations needed to build freestanding.
