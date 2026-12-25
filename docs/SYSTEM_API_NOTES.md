# System API Checklist & Notes

- [ ] Verify `Cargo.toml`, `build.rs`, and `metadata.json` match `apps/keys` (`-pie`, `id` 1..47 B, strict JSON keys).
- [ ] Confirm `Sys::from_raw(api)` ABI check and `launch_uri` handling (`""` from menu).
- [ ] Audit stack usage (`<= 32 KiB`, or 64 KiB in one firmware build, shared with OS); move large buffers to `static` and check `code+data+bss <= 1 MiB`.
- [ ] Verify `EV_QUIT` polling during long loops and `wrapping_sub` timers.
- [ ] Confirm fallbacks for `display.direct` (`blit`), `sys.ui()` (section 4 drawing), and `audio_open` / `write_file` failures.
- [ ] Check SD card I/O rules: 8.3 new-file names, `rename_file` for long names, pre-`mic_open` file creation (~0.6 s), and `bt_send` cancellation on exit.
- [ ] Verify `microphone` / `camera` permissions and `camera_film` buffer alignment (multiple of 256, 16 KiB..1 MiB, last 8 KiB scratch).
