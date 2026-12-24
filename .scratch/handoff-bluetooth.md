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
Nothing of the Bluetooth session work has run on the phone, and no file has been transferred with it.

Design: `os/kernel/src/bluetooth.rs`, `os/kernel/src/incoming.rs`, `GLOSSARY.md`, `docs/AGENT_UI_NAVIGATION.md`. Tests: `os/kernel/tests/bluetooth.rs`, `tools/sim/tests/{e2e,calls}.rs`. Unchecked by a person: `human-check-needed.md`.

## Bluetooth is in every build

User's decision, 2026-12-23: Bluetooth is finished peripheral code, not a trial. The `bt-trial` feature and `E281_BT_TRIAL` are gone; no SD file. The layout is in `vendor/ergo/e281/layout.x`, sizes in `docs/RAM.md`.
Anything cut from the Bluetooth code to save space needs the user's approval first.

## Next

The agreed phone check is done, results in `docs/BLUETOOTH.md`, E-BT-36; the bond of the earbuds is back on the card. Open: the first start of Bluetooth from a flash build, on the next allowed flash write.

- On the paired Bluetooth page `Unpair` deletes the bond; see `docs/AGENT_UI_NAVIGATION.md`.
- The phone runs a RAM build until the next restart; its flash holds `20261223-074947-84287963`.

Noticed, not changed: in `os/platform/sc6531/src/usb/debug.rs` opcode 14 is matched twice, so the FM self-test read is unreachable.

## Decisions by the user

- The request appears over any app and pauses it. End means Decline and does not close the app.
- Automatic decline after 30 s everywhere, the shell included.
- After Accept the app stays paused; progress and result appear in the same window.
- Settled in the same design round: the window waits for a recording or filming to end; power-on and search keep blocking; the diagnostics page talked to the driver directly (removed since, see E-BT-37).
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
- Helper scripts in `/private/tmp/claude-501/s/445283818470/scratchpad`: `load.sh` (build and load into RAM), `ph.sh` (keys and screenshots), `card.sh` / `eject.sh` (card on the Mac), `pngs.py`. Full reload: `tools/e281 reboot`, 40 s, `load.sh`.
- 95 deletions under `feature_phone_icons_transparent (2)/` in the working tree are not from this work; they were kept out of every commit.
- Full earlier history: `/Users/patrick/.claude/projects/-Users-patrick-sc6531e-os/17739777-1084-47e9-a584-a470413ed544.jsonl` (contains private data).

## Suggested skills

- `firmware-re`: memory layout, linker script, controller start-up.
- `mattpocock-skills:codebase-design`: vocabulary for the review candidates.
- `mattpocock-skills:grilling`: when the user picks the next candidate.
- `mattpocock-skills:diagnosing-bugs`: the camera stall.
