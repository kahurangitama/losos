---
source_path: docs/need_improve/LANGUAGES.md
source_rev: 2bfb851
status: active
canon_ref: docs/canon.ai.md
---

# Interface languages and text entry

## Scope & Layer

- `OS_CORE`: language packs (`.lng`), text entry modules (`.inp`), T9. Everything is `soc:all`; the only hardware seam is `sc_hal::Storage`.

## Contracts

Little-endian. English is built in for both; everything else is on the card, as an extension in `/ext` (from Caviar, `CAVIAR.ai.md`) or as a loose file in the paths below.

| | Language pack | Text entry module |
|---|---|---|
| Card path | `/lang/*.lng` | `/input/*.inp` |
| Magic, version | `SLNG`, 1 | `SINP`, 1 |
| Header | 44 bytes | 512 bytes |
| In memory | the whole chosen pack, <= 32 KiB `[UPDATED_FROM_CODE]` | the chosen header + a 1 KiB read buffer |
| Considered | first 8, extensions first | first 8, extensions first |
| Built from | `lang/<code>.txt` | `lang/input/<code>.txt` + `lang/words/<code>.txt` `[UPDATED_FROM_CODE]` |

- **Pack key**: FNV-1a 32 of the exact English text. Entries are sorted by hash; `LangPack::parse` checks all of them.
- **Fallback**: no pack, damaged pack or missing text -> English.
- **Identity**: the `code` in the header (<= 4 bytes), not the file name. A second file with the same code is skipped; a pack with code `en` is ignored.
- **`en.inp`** adds only T9; the built-in multi-tap layout stays method 0.
- **Module index**: `10^depth + 1` u32 offsets by the first `depth` keys; `mkapp` uses depth 5, the reader accepts 1..=6. Words: <= 24 letters, commonest first.
- **T9 lookup** reads the card at each key press and offers <= 8 candidates: whole words, then beginnings of longer ones.
- **Saved settings**: language code (4 bytes), then layout code (4 bytes); bit 7 of the layout's last byte = T9.

## Entrypoints & Refs

- Formats -> `os/abi/src/lang.rs` (`LangPack`, `lang_hash`, `LANG_MAX`), `os/abi/src/input.rs` (`InputHeader`)
- Packs on the phone -> `os/shell/src/lang.rs` (`tr`, `Languages::scan`, `Languages::load`)
- Text entry and T9 -> `os/kernel/src/input.rs` (`Input::scan`, `key`, `look_up`)
- Load at boot and card insertion -> `os/shell/src/runner.rs` (`load_language`)
- Saved codes -> `os/shell/src/settings.rs` (`decode_settings`)
- App API -> `os/kernel/src/shims.rs` (`input_name`, `input_select`, `input_open`, `input_key`, `input_state`)
- Packers -> `tools/mkapp/src/lang.rs`, `tools/mkapp/src/input.rs`; word lists -> `tools/fetch_words.py`
- Tests -> `os/shell/tests/lang.rs`, `os/kernel/tests/input.rs`; screens -> `os/shell/examples/preview.rs`

## Hard Constraints

- Changing an English text changes its key: update every `lang/*.txt` in the same commit.
- New shell texts: `title`, `softkeys`, `keys`, `toast`, `choices` translate their argument; use `tr("...")` elsewhere and `Text::say("{} of {}", ...)` for values.
- `{}` are filled in order. The packer checks their number, not their meaning.
- Do not translate `match` keys, stored settings or hardware diagnostics. Apps bring their own texts.
- `tr` results die at the next `Languages::load`; copy them, never store them.
- Every character must be in the first four UI fonts (`sc_nui::font_has`: Latin and Cyrillic).
- `@key` lines: all ten, <= 24 bytes each; a letter may be on one key only. Words with other letters are dropped silently.
- `make input` without a word list only prints a message and builds a module without T9.
- Call `Input::accept` before using or changing the text from outside.
- Anyone distributing the word lists or modules must credit the sources: FrequencyWords (CC BY-SA 4.0), LibreOffice dictionaries (Ukrainian MPL 1.1, English per its `en` folder). The lists and their sources are in git under `lang/words/` `[UPDATED_FROM_CODE]`.

## Open Hypotheses

- T9 speed on the phone: time a key press in the largest slot of `uk.inp` (7676 bytes, up to 8 reads of 1 KiB). `soc:sc6531e`
