# Quantitative resource engineering

## Budget actual memory
- Establish each physical bank's confirmed usable range and reserved areas, not a marketing capacity. Separate RAM, flash, cache, MMIO, ROM and memory-mapped aliases. Do not count aliased bytes twice.
- Use linker output and map to identify .text, .rodata, initialized .data (flash load image plus RAM run cost), zero-initialized .bss, .noinit, heaps, stacks, DMA and alignment/gaps. Account for loader/header, assets, erase-block rounding and ROM tables.
- Estimate and measure peak simultaneous allocations, not summed lifetime allocations or individual maxima from impossible concurrent paths. Include worst-case nested calls/interrupts, allocator metadata, fragmentation, guard/reserve and driver buffers. Report estimates vs measured values.
- Memory budget script accepts a JSON object, e.g.:
```json
{"pools":[
  {"name":"draw-ram","capacity":8192,"reserve":1024,"items":[
    {"name":"8-line RGB565 tile","bytes":3840,"count":1,"align":4},
    {"name":"decoder scratch","bytes":1024,"align":8}
  ]},
  {"name":"asset-flash","capacity":65536,"reserve":4096,"items":[
    {"name":"glyph bitmaps","bytes":64,"count":96,"align":1}
  ]}
]}
```
All example capacities are hypothetical, not SC6531E facts. Each entry uses per-object rounded allocation multiplied by count. Items must be simultaneously resident in a pool, independently rounded with an already suitably aligned base; explicitly account for inter-object linker holes/metadata if necessary. Reserve is charged to capacity. Script does not parse map files or model lifetimes. Run separate worst-case scenarios for different mutually exclusive workloads.

## GUI cost model
- RGB565 bytes = width × height × 2 (tight); stride-aligned bytes = stride × height. 240×320 = 153600 B; double buffering = 307200 B. 240px × 8 lines × 2 = 3840 B. Track extra buffers, transform scratch and draw-state overhead.
- Packed alpha glyph row bytes = ceil(width × bpp / 8), total = row bytes × height for row-aligned storage. At 16×16: 32/64/128/256 bytes for 1/2/4/8bpp. Non-byte-aligned widths require exact pack specification. Include glyph offsets, advances, Unicode mapping, compression and cache overhead.
- Blend channel value with coverage a (0..A) via rounded integer arithmetic: (fg*a+bg*(A-a)+A/2)/A, with widths adequate for intermediate values. For RGB565 unpack channel widths 5/6/5; verify byte order and visual result. Handle a=0/A as fast paths. Benchmark division vs lookup vs SIMD only if actual CPU supports it.
- If background is not readable from GRAM, use known background pixels, compositing tiles or redraw. Never assume readback is free. Test dirty rect coverage, clipping and overlapping widgets.
- For decompression, compare peak working set, flash savings, decode time, random accessibility, and malformed-input bounds. Select tile sizes with measurable latency/throughput.

## Performance discipline
- Record CPU clock source/divisor and measured timer frequency. cycles = elapsed_seconds × confirmed clock only when stable. Separate host elapsed time from target compute cycles, wall time with interrupts and transfer latency.
- Measure boot, redraw, input-to-screen latency, audio underruns, SD read and idle; collect median and worst/quantiles with fixed repeatable workloads, warm/cold conditions.
- Compare compiler optimization flags and link-time garbage collection against measured size and correctness. Avoid speculative micro-optimization before profiling. Inspect generated code for unexpected division, soft-float and libc helper dependencies.
- Make tradeoff tables: baseline, candidate, RAM, flash, stack, timing, complexity, visual quality, risk; include numeric units and unknowns. Enforce budgets in tests/build when actual capacity is known.
