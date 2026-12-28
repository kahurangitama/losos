---
source_path: os/hal/src/card.rs
source_rev: feature/card-layout
status: active
canon_ref: docs/guides/CANON.all.md
---

# The memory card: what lies where (OS 0.9.4)

## Scope & Layer

- `OS_CORE`, `soc:all`: paths, the move from older systems, what apps may reach. FAT32 itself: `os/fat`.

## Contracts

| Path | What | If deleted |
|---|---|---|
| `/.losos` | the system's folder: hidden by the dot and by the FAT attribute | |
| `/.losos/apps/*.cvr` | apps and extensions | they are gone |
| `/.losos/cellular/SMS1.BIN`, `SMS2.BIN` | messages, two copies written in turn | messages lost |
| `/.losos/cellular/CALLS.BIN` | calls and their totals | list lost |
| `/.losos/data/<app>/` | `camera`, `recorder`, `radio`, `gallery`: settings; `browser`: favourites with their icons; `gb`, `kingdoms`: saved games | settings, games lost |
| `/.losos/data/mail/` | Mail: `MAIL.ACC` (address, servers, sealed password), `MAIL.LST` (the first 20 of the inbox), `MAIL.DRF` (draft) | asked for again, fetched again, lost |
| `/.losos/cache/MENU.IDX` | the menu | made again; order from the settings, first 48 tiles |
| `/.losos/cache/store/`, `parts/` | Caviar's lists and pictures; unfinished downloads | fetched again |
| `/Screenshots`, `/Received`, `/DCIM`, `/Recordings` | screenshots, files by Bluetooth, camera, recorder | the user's |

- **In the phone's memory**, with the settings: the paired Bluetooth device and the permissions of apps. Messages only while the card cannot be written.
- **Move from older systems**: `arrange` runs at boot, on card insertion and after USB storage. It reads the root once; only if old files are there does it move them. `Storage::relocate` changes directory entries, never data. A move cut by a power loss leaves two names for one file; the next start removes the old one.
- **Name taken** at the new place (an older system ran in between): saved games and settings: the file there stays as `old <name>`; packages: replaced; messages: read, joined and then deleted by `Messages::load`; screenshots and received files stay in the root.
- **Apps** use the paths they always had: `app_path` leads `/saves/*`, `/CAMERA.CFG`, `/RECORDER.CFG`, `/RADIO.CFG`, `/GALLERY.DAT`, `/BROWSER.DAT` into `/.losos/data`. `/.losos` is refused to them.

## Entrypoints & Refs

- paths, `arrange`, `app_path` -> `os/hal/src/card.rs`
- bond and permissions taken over -> `os/shell/src/runner.rs` (`take_over`)
- `relocate_at`, `mkdir_at`, long names -> `os/fat/src/write.rs`

## Hard Constraints

- An OS before 0.9.4 sees none of the moved files: messages, apps and saved games look lost there. Copy the card before trying a new system from RAM.
- Do not write into the old places: `arrange` takes whatever is there for the newer file.
- The refusal of `/.losos` is no protection against a hostile app: apps are native code in one address space.
