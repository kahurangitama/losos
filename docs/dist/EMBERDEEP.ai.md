---
source_path: none (written with the code)
status: active
---

# Emberdeep, «Остання жарина» (needs OS 0.9.3; music needs the synthesizer, OS 0.9.6)

## Concept

One ember is light, clock and magic: it dies in 150 s, skills cost it, kills, braziers and burnt loot feed it. When it is out, the Shade hunts the hero and cannot be killed. At each gate: carry the treasure home, or go deeper behind one of two omens. The dead keep 30% of the gold and no things.

## Why it plays anew each time

| Source | Where |
|---|---|
| Three ways to make a floor (halls, caves, cells), 4 looks | `map.rs` |
| 8 monsters, 6 kinds of champions, 3 guards (floors 4, 8, 12, then again), mimics, the Shade | `game.rs` `KINDS`, `elite` |
| 10 omens, two offered at each gate | `game.rs` `omen` |
| 24 gifts, 5 kinds that wake at three; also as powers of legendary things | `game.rs` `power` |
| Loot: 6 slots, 4 rarities, 16 qualities | `item.rs` |
| Home: upgrades, 8 gifts to buy, stash with an heirloom to take along, 10 vows | `save.rs`, `pages.rs` |
| Descent of the day (seed from the date) and by code: without anything from home | `lib.rs` `begin` |

## Contracts

- `game.rs` goes in ticks of 25 ms and knows no screen; the same seed, floor and omen make the same floor. Loot also depends on what is done.
- Half-size frame by default, sharp one in the pause menu; text through `Engine::present_with`. At most 40 pictures a second.
- A cell is drawn as bright as it is near: nothing beyond the ember is drawn, so a dark floor is also a fast one.
- Saves `/saves/EMBER.SAV` and `.BAK` (the system keeps them in `/.losos/data/gb/`), with a checksum. A descent is kept as it was at the top of its floor.
- Letters: the atlas of `apps/kingdoms/core/assets`.

## Verified

- Host: 900 floors in one piece; a bot plays 80 descents: half of them end before floor 9 (warrior) and 5 (mage), some reach 16. `tools/sim/tests/ember.rs`.
- Emulator: 36-42 pictures a second without the limit, with music.
- `[PENDING]` The phone: speed, keys held together, how hard it is for a person.
