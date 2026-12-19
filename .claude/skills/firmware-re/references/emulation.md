# Host simulation and CPU emulation

Pick the smallest faithful environment; complete SC6531E SoC emulation is not assumed to exist.

| Option | Best use | Limitation |
|---|---|---|
| Native host unit tests | Portable parser, layout, rendering, state machines | Host pointers, packing, undefined behavior and endianness may differ |
| Mock bus / HAL | Protocol, call order, expected writes, fault injection | Only models assumptions, not electrical behavior |
| Unicorn | Isolated verified ARM/Thumb function execution | No actual SoC peripherals; CPU model coverage varies |
| QEMU | Supported CPU/board system models, integration harness | Do not equate a generic ARM board with SC6531E |
| Physical debugger/trace | Real target behavior | Depends on available hardware, authorization and verified electrical connection |

- Build a minimal harness: immutable input hash, confirmed architecture/mode/endian, regions with bounds and permissions, stack with verified or synthetic address, initial register values and stop condition. Keep synthetic addresses explicit; don't invent target addresses or silently remap every fault.
- For a function harness, load the actual bytes and relevant literal/data ranges from established file mapping. Provide external dependencies via explicitly documented stubs and record their assumptions. If an MMIO access is unknown, log and stop or inject only a fixture-derived response.
- Track instruction/elapsed limits, memory reads/writes, invalid addresses, call/return events, register changes and relevant output. Reject unbounded execution. Do not run untrusted firmware natively or expose it to host devices or secrets.
- Use different fixtures for error and boundary paths. Cross-check actual assembly, reference implementation, captured device behavior and emulator output separately.
- A passing mock verifies the code against the mock contract, not the true controller. Report missing register semantics, timing, interrupt, DMA, cache/MMU and peripheral support. Upgrade confidence only with independent evidence.
- For QEMU verify installed targets/models and supported CPU; select matching ISA and map only explicitly understood peripheral models. If unavailable, use targeted function tests and host simulation.
