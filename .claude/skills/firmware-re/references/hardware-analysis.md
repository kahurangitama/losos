# Hardware and peripheral investigation

Obtain applicable datasheets and confirm PCB revision, supply/logic levels and test-point identity first. Work on user-owned hardware; avoid probing mains, battery terminals unsafely, RF, SIM or calibration. Request permission before invasive tests, attaching powered instrumentation or performing side-effecting operations. Use manufacturer-rated equipment and current limits; if voltage/interface is uncertain, stop pending verification.

## Register reconstruction
- Start from stock init and steady-state callers and map the peripheral by access patterns and clock/reset relationships. Record address space, register width, direction, masks, sequences, observed values, source, side effects, unknown bits.
- Correlate writes with actual behavior or captures. Don't bulk-read arbitrary MMIO as a "scan": reads can clear status, pop FIFOs or affect state. Never blindly write guessed values.
- Trace dependency chain: power, clock gate, reset, pinmux, peripheral config, data path, interrupts/DMA, completion, low-power entry/exit. Establish known-good observation after each stage.
- Infer register fields from multiple observed accesses and where possible isolated, authorized reversible experiments. Do not rely on a sibling-chip table without target validation.

## Bus and board workflow
- Capture a baseline from stock firmware when possible with safe, correctly rated instruments. Document probe points, ground reference, voltage, sample rate, decoder settings, clock, timing and test stimulus.
- GPIO/keypad: map direction, pull, active level, matrix and wake events. Check debouncing and ghosting.
- SPI: determine mode, word size, CS polarity, data/command lines, reset, max observed clock (not assumed safe max), and transaction boundaries. For parallel LCD distinguish command/data strobe timing and bus width.
- I2C: identify voltage, pull-ups, address convention (7-bit vs shifted), start/repeated-start, ACK/NACK and timeout; avoid indiscriminate scans on unknown devices.
- UART: verify logic-level compatibility before connecting, then baud, framing, polarity and safe read-only logging. Debugging ports can have pinmux or wake restrictions.
- SD: distinguish SPI and native controller operation; verify block length, card status, buffering and filesystem layer. Do not test writes to raw sectors.
- Audio: confirm sample rate, frame encoding, buffer handoff, clock, codec path and latency; user-visible headphone support requires actual profile/device testing.
- LCD: verify panel ID path and electrical interface. Use color bars/corners and varied transfer sizes to isolate mapping, pixel format, endian, stride and rotation issues.
- DMA: ensure alignment, physical/bus addresses, cache coherency, ownership, buffer lifetime and interrupt/timeout completion. Check descriptor/memory bounds.

Never infer full hardware support just because source code names a peripheral or because an emulator accepts register writes. Report which signals and outputs were directly observed.
