# Interface languages

English is built into the shell; its texts in the source are the keys. Every other language is a separate file, `/lang/<code>.lng` on
the memory card. The phone lists up to five of them in Settings > Phone settings > Language and keeps only the chosen one in memory
(at most 16 KiB). A text the pack lacks, or a missing pack, falls back to English.

## Adding a language

1. Copy `lang/uk.txt` to `lang/<code>.txt`, set `@code` (at most 4 letters) and `@name` (the language's own name).
2. Translate the right side of every `English = translation` line. Keep every `{}` (a value goes there, in the same order) and leave
   the left side alone.
3. `make lang` writes `build/lang/<code>.lng` and refuses missing `{}`, duplicates and letters the font lacks (it has Latin and
   Cyrillic). Copy the file to `/lang` on the card.
4. `cargo run -p sc-shell --example preview -- <outdir> build/lang/<code>.lng` draws the screens; look for texts that are cut off.

`cargo test -p sc-shell --test lang` fails if a file in `lang/` lacks a text the shell shows.

## In the shell's source

`title`, `softkeys`, `toast` and `choices` translate by themselves. Other texts go through `tr("...")`, texts with values through
`Text::say("{} of {}", ...)`. Stored settings and `match` keys stay English. Hardware diagnostics stay English; apps bring their own texts.
The file format is described in `os/abi/src/lang.rs`.
