# Interface languages

English is built into the shell; its texts in the source are the keys. Every other language is a separate file, `/lang/<code>.lng` on
the memory card. The phone lists up to five of them in Settings > Language & input and keeps only the chosen one in memory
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

# Text entry

English by several presses per letter is built in (`os/kernel/src/input.rs`). Every other layout is a module `/input/<code>.inp` on the
card: ten keys and, for T9, a list of words by frequency. Only the 512-byte header of the chosen module stays in memory; the words are
read at each key press. The phone lists up to five modules; the choice is the same in every text field and is saved.

To add one, write `lang/input/<code>.txt` (`@code`, `@name`, ten `@key` lines) and put the words, commonest first, one a line, in
`build/words/<code>.txt`; without that file the layout has no T9. `make input` writes `build/input/*.inp`. The file format is described in
`os/abi/src/input.rs`.

`tools/fetch_words.py` makes the English and Ukrainian lists. They are not in git; whoever distributes the modules must credit:

- word frequencies: [FrequencyWords](https://github.com/hermitdave/FrequencyWords) by Hermit Dave, from OpenSubtitles, CC BY-SA 4.0;
- spelling: the [LibreOffice dictionaries](https://github.com/LibreOffice/dictionaries), Ukrainian under MPL 1.1, English under the
  licences in its `en` folder.
