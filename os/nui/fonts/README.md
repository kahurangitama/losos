# Font sources

`lv_font_montserrat_*.c` are the Montserrat Medium fonts (SIL Open Font License) with the FontAwesome 5 symbols (CC BY 4.0) as
converted by LVGL 9 (MIT, see `LICENCE-LVGL.txt`). They are only input for `tools/gen_fonts.py`, which writes
`os/nui/src/fontdata.rs`; they are not compiled.

`ui.svf` (feature `vector-font`) holds the outlines of PT Sans Caption, © ParaType, SIL Open Font License 1.1, Reserved Font Names
"PT Sans", "PT Serif" and "ParaType". `os/nui/src/svf.rs` draws it at run time; the FontAwesome symbols stay bitmaps, in
`os/nui/src/fontsyms.rs` (`tools/gen_fonts.py icons`).
