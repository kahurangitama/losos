# Font sources

`lv_font_montserrat_*.c` are the Montserrat Medium fonts (SIL Open Font License) with the FontAwesome 5 symbols (CC BY 4.0) as
converted by LVGL 9 (MIT, see `LICENCE-LVGL.txt`). They are only input for `tools/gen_fonts.py`, which writes
`os/nui/src/fontdata.rs`; they are not compiled.

`ui.svf` holds the outlines of PT Sans Caption, © ParaType, SIL Open Font License 1.1, Reserved Font Names
"PT Sans", "PT Serif" and "ParaType". `os/nui/src/svf.rs` draws it at run time; only the
FontAwesome symbols are bitmaps, in `os/nui/src/fontdata.rs`.

- `swift tools/font_glyphs.swift "…"` adds the glyphs of the given characters to `ui.svf` (at most `MAX_GLYPHS` in `svf.rs`).
- `swift tools/font_kerning.swift` writes the kerning pairs, `os/nui/src/kern.rs`.
