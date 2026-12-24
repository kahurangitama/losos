# AGENTS.md

Firmware OS targeting Spreadtrum/Unisoc **SC6531E** feature phones (architected for multi-platform expansion).
Primary stack: **Rust (`no_std`)**, **C** (vendor HALs / external libraries), and **ARM Assembly** (boot, context switch, ISR critical paths).

---

## 1. Build, Lint & Test Commands

- **Build firmware:** `[e.g., cargo build --release --target thumbv5te-none-eabi]`
- **Build app package (`mkapp`):** `[e.g., ./tools/mkapp ...]`
- **Host unit tests:** `[e.g., cargo test --workspace --exclude firmware-target]`
- **Lint & format:** `[e.g., cargo clippy --all-targets && cargo fmt --check]`
- **Static analysis (C):** `[e.g., clang-tidy / cppcheck command]`

---

## 2. Repository Architecture
<!-- [TODO: Fill in your top-level directories and responsibilities] -->
- `kernel/` — `[e.g., Core OS scheduler, memory management, IPC]`
- `arch/` — `[e.g., ARM926EJ-S startup, vector tables, context switching]`
- `drivers/` — `[e.g., SC6531E peripherals, display, keypad, UART, SPI]`
- `vendor/` — `[e.g., External C libraries and SoC headers]`
- `tools/` — Flashing, lab console, emulator, and `mkapp` utilities.
- `docs/for_agents/` — Task-specific agent manuals (load on demand).

---

## 3. Progressive Disclosure (Task-Specific Docs)
- Follow [Documentation Guide](docs2/DOCS.md) when writing or editing documentation.
- Do not preload all docs. Read these **only** when the task requires them:
- **Hardware, Flashing & Emulation:** Before running anything in `tools/` (flashing, lab console, emulator, `mkapp`), read `docs/for_agents/AGENT_TOOLS.md`.
- **UI & Screen Flows:** Before modifying UI code, layouts, or keypad navigation, read `docs/for_agents/AGENT_UI_NAVIGATION.md`.

---

## 4. Firmware & Language Standards
- **Rust (`no_std`):** Avoid heap allocations in core/ISR paths unless explicitly designed for it. Document `// SAFETY:` invariants on every `unsafe` block.
- **C & FFI:** Keep C-to-Rust FFI boundaries thin and explicitly typed (`#[repr(C)]`). Never assume struct padding or alignment without compile-time assertions.
- **ARM Assembly:** Preserve ABI register conventions (`AAPCS`), stack alignment, and interrupt mask states across all critical paths. Comment cycle-sensitive or hardware-errata workarounds.
- **MMIO & Concurrency:** Use `read_volatile` / `write_volatile` (or PAC register abstractions) for all hardware registers. Prevent data races between ISRs and main threads via critical sections or atomics.

---

## 5. Hard Boundaries (Never Do)
<!-- [TODO: Add project-specific forbidden actions] -->
- **Never** run flashing or destructive hardware commands against a physical device without explicit user confirmation.
- **Never** modify `[e.g., vendor/ third-party C blobs or linker scripts]` unless explicitly instructed.
- **Never** commit binaries, build artifacts (`target/`, `*.pac`, `*.bin`), or local lab logs.
- **Never** claim hardware/emulator verification passed unless actually executed and confirmed.

---

## 6. Execution & Token Discipline
- **Search before reading:** Use targeted `rg` queries and read specific line ranges; never scan entire directories or generated files.
- **Minimal diffs:** Make surgical patches. Preserve existing architecture, naming, and conventions without unrelated refactoring.
- **Batch & filter:** Batch independent read/search tool calls. Pipe verbose compiler/build logs to show only errors and surrounding context.
- **Stop & reassess:** Run targeted checks before full builds. After **2 failed attempts** at fixing an issue, stop and reassess the root cause before trying again.
- **Concise reporting:** Output only meaningful changes, verification results, risks, and blockers—no filler or restating the prompt.
