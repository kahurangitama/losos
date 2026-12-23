# Handoff: LOSOS' (Ergo E281, SC6531E), Bluetooth session work

Repo `/Users/patrick/sc6531e_os`, branch `Improvements`, nothing pushed. The user writes Ukrainian; answer in Ukrainian, short.
Secrets are left out on purpose (SIM PIN, phone numbers, Bluetooth address and link key).

## Where things stand

Request in progress: "закоміть анімації. Потім окремо бренча Improvements і першим бери сеанс Bluetooth."

| Commit | What |
|---|---|
| `e236dff` (main) | animations, wallpapers |
| `ba60977` | Bluetooth session moved into the kernel |
| `7babff4` | one transfer owner, sending goes on under an app |
| `5b01ae9` | "Receive file?" window over the running app |
| `96120a6` | one-line fix: `5b01ae9` did not compile with the controller enabled |

Checks on `5b01ae9`: `cargo test --offline --no-fail-fast` in `os/` 484 passed, 0 failed, 1 ignored (includes the simulator tests); `make check-release` clean.
Neither compiles the `bt-trial` code, which is how the error got through. After the fix the code passes rustc; linking fails (below).
Nothing of the Bluetooth session work has run on the phone, and no file has been transferred with it.

Design: `os/kernel/src/bluetooth.rs`, `os/kernel/src/incoming.rs`, `GLOSSARY.md`, `docs/AGENT_UI_NAVIGATION.md`. Tests: `os/kernel/tests/bluetooth.rs`, `tools/sim/tests/{e2e,calls}.rs`. Unchecked by a person: `human-check-needed.md`.

## The blocker: the Bluetooth image no longer fits

- Bluetooth exists only in the `bt-trial` variant (`E281_BT_TRIAL=1 tools/e281 ram-cycle ...`). Ordinary builds show "Bluetooth is not available in this firmware build".
- Linker, `vendor/ergo/e281/bt-trial.x`: `.bt_code` overflows `CODE` (0x74000) by 208,732 B; also "RAM overflow: bss + arena + stack do not fit" (amount not measured) and an overlap with `.bt_icons`.
- Controller images in `build/bt`: 206,536 + 14,292 B, placed in `CODE` as `.bt_image`. Without them `CODE` would have about 12 KB to spare.
- The last `bt-trial` ELF is from 2026-12-22 07:53. That the overflow predates this branch is inferred from sizes (step 3 added about 2.6 KB); no older commit was built to confirm it.

Options given to the user:
1. Read the controller images from the SD card when Bluetooth is turned on (my recommendation). RAM must be freed separately; no Bluetooth without a card.
2. Use the vendor MiB 0x04000000-0x04100000. Not proven free; a canary test was offered earlier, no answer.
3. Leave GSM and wallpapers out of the test build: about 43 KB of code, not enough.

**Open question, unanswered:** whether to rework the test build so that the controller firmware is read from the SD card, adding one 221 KB file to the phone's card.

## Next, once an image fits

The user agreed to a phone check: RAM build only, pair with their Mac, one test file each way, `/BTBOND.BIN` copied first and restored at the end. Also to measure: whether the Mac waits the full 30 s for an answer.

- Backup, byte-identical: `/private/tmp/claude-501/s/445283818470/scratchpad/bt/BTBOND.backup` (link key: keep local, never print). The original on the card is unchanged.
- Same directory: `opp_send` (built from `tools/bt/opp_send.swift`, waits 40 s for an answer) and `BTTEST.BIN` (40,000 random bytes). The Mac already lists the phone, so pairing may not be needed.
- On the paired Bluetooth page `Unpair` deletes the bond; see `docs/AGENT_UI_NAVIGATION.md`.
- The phone now runs the flash build `20261223-074947-84287963`.

Noticed, not changed: in `os/platform/sc6531/src/usb/debug.rs` opcode 14 is matched twice, so the FM self-test read is unreachable.

## Decisions by the user

- The request appears over any app and pauses it. End means Decline and does not close the app.
- Automatic decline after 30 s everywhere, the shell included.
- After Accept the app stays paused; progress and result appear in the same window.
- Settled in the same design round: the window waits for a recording or filming to end; power-on and search keep blocking; the diagnostics page talks to the driver directly.
- Separate commits on `Improvements`; no push was asked for.
- Animation work: "аппки не чіпай лише шелл". Figma design is paused by the user.

## Permissions as they stand

- Flash: the one write the user allowed has been used. RAM builds are the normal test path.
- Paid internet: up to 5 attempts and 100 KB in total; 4 attempts used, about 97 KB left. The last is waiting for a good signal.
- SMS: both allowed messages used. No number was agreed for an outgoing call. The user makes incoming test calls.
- Sound and SD bans were lifted. Hardware sound tests start quiet (memory `audio-start-quiet.md`).
- NV is never written (`docs/GSM.md`, `docs/HARDWARE_RESEARCH.md`).
- What the user has not checked goes into `human-check-needed.md`; they asked not to be the one checking for now.

## Other open work

- Architecture review candidates 2-7: `/var/folders/4s/f0xz1c9n7pj0yd0dpdgfz0640000gn/T/architecture-review-20261223-193419.html`. Candidate 4 touches apps.
- Backlog, simplest first (the user asked for this order): camera video recording (stall cause unknown; MP4/3GP needs a software encoder, undecided), GPRS first version, network stability, internet for apps, deep sleep, GPRS Class 12. See `docs/TODO.md`, `docs/GSM.md`.
- The user's impression of the animations is still awaited.
- Not yet told to the user: saving to flash while in the network is safe by design but untried with a real write.

## Working notes

- `AGENTS.md` first; `docs/TOOLS.md` before anything in `tools/`. Memory index: `/Users/patrick/.claude/projects/-Users-patrick-sc6531e-os/memory/MEMORY.md`.
- Shell commands need `export PATH=/opt/homebrew/opt/rustup/bin:$PATH`.
- Helper scripts in `/private/tmp/claude-501/s/445283818470/scratchpad`: `load.sh` (build and load into RAM; passes `E281_BT_TRIAL` through), `ph.sh` (keys and screenshots), `card.sh` / `eject.sh` (card on the Mac), `pngs.py`. Full reload: `tools/e281 reboot`, 40 s, `load.sh`.
- 95 deletions under `feature_phone_icons_transparent (2)/` in the working tree are not from this work; they were kept out of every commit.
- Full earlier history: `/Users/patrick/.claude/projects/-Users-patrick-sc6531e-os/17739777-1084-47e9-a584-a470413ed544.jsonl` (contains private data).

## Suggested skills

- `firmware-re`: memory layout, linker script, controller start-up.
- `mattpocock-skills:codebase-design`: vocabulary for the review candidates.
- `mattpocock-skills:grilling`: when the user picks the next candidate.
- `mattpocock-skills:diagnosing-bugs`: the camera stall.
