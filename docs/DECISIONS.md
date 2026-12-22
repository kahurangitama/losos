# Decisions made without asking, and questions for review

Each entry: what I decided, why, and what to say if you want it different. Newest at the bottom. Nothing here was
confirmed with you; all of it is easy to change.

## 2026-12-18
1. **App wall clock in the UI API.** Added `UiApi::wall_clock` (seconds since 2000-01-01, <0 when the clock is not set) and
   `Ui::wall_time()` in the SDK, instead of a new System API call: the clock lives in the shell, and the UI table is
   already the shell's. Calendar opens on today, Clock's world tab uses it.
2. **World clock treats the phone's clock as the local time of a "home" city** (pick it with OK; it is not saved, apps have
   no storage yet) and shows other cities by their standard-time offset. Daylight saving is **not** applied: a table of
   rules per city is a data maintenance job. Question: do you want DST rules for a few regions?
3. **Alarm clock is not built.** It needs the OS to wake the phone from the RTC alarm and play a sound; the audio path still
   buzzes (see `docs/HARDWARE_RESEARCH.md`). Wrong to ship an alarm that might not ring.
4. **Home screens implemented as proposed in `docs/UX.md`**: Left = widget screen (clock, battery, SD card), Right = menu,
   Up/Down = notifications, OK opens one, End clears the selected one. Sources so far: low battery (<= 15 %, cleared above 20 % or on
   charge) and "clock not set". Question: which other events should post notices (SD card inserted/removed, USB
   connected, alarm/timer finished)?
5. **Shortcuts only work in the shell, not inside apps.** Apps get their events straight from the kernel, so the shell cannot
   see `*`+Up there. Done in the shell: hold Up on Home (0.6 s) = control panel (drops from the top), hold Call on
   Home = recent apps, `*` + Up/Down = volume (`*` is delivered on release, so typing `*` still works, one key later).
   Not done: a system layer inside the kernel's event loop for apps (needs a design decision: where the overlay is
   drawn while an app owns the screen). Question: is "no shortcuts inside apps" acceptable for now?
6. **Recent apps is a launcher list, not a task switcher.** Apps are started and ended (no suspend), so there is nothing to
   switch back *to*: the list just relaunches. A real switcher needs apps that can keep their memory while another runs.
7. **Screenshot (`*` + OK) shows a toast only** until SD card writing exists.
8. **Control panel: Power bank row says "Not available yet"** until the GPIO is found (needs the phone, see research notes).

## 9. SD card writing (2026-12-18)
- Added FAT32 write support (create/replace/delete/mkdir, 8.3 names for new files) and `SdCard::write_block` (CMD24 PIO).
  Verified only in the emulator (image passes `fsck_msdos` apart from a stale FSInfo free-cluster count) - **not tested on the phone**.
  Suggest: first phone test = `*`+OK on Home (saves `/SHOTnnnn.BMP`), then check the card on a computer.
- Writes are refused in the extra (internal) volume; only the SD card is written.
- Decision: screenshots are 16-bit top-down BMP so the frame buffer is copied without conversion.
- Question: FSInfo free count is left stale (fsck warns, nothing breaks). Update it?

## 10. Music, launcher and Books (2026-12-18)
- Music now draws with the widget toolkit (same keys and screens as before; the pixel version stays as the fallback when the OS has no toolkit). `UiApi` grew `image`, `resize`, `set_pos`. Album art uses `image` (only one image at a time).
- Launcher: hold OK on an entry opens Options (Move / Info). Move: arrows swap the entry with its neighbour, OK or Back drops it; the order is saved with the settings (9 extra bytes after the wallpaper path; old saves still load). In Tools, hold OK shows Info.
- Info shows name, whether it is built in, and the app id. **Question:** `.sexy` metadata has no version/author fields. Adding them means a format change; I did not do it (`docs/SEXY.md` is append-only). Suggest a new optional metadata section.
- Menu layouts are now Grid / List / Large icon (Settings > Phone settings > Menu layout). 4x4 not done: there are only 9 entries, so it would be a grid with empty cells. Revisit when the Tools apps can be pinned to the menu.
- Books also opens `.html` and `.htm` (tags stripped, entities decoded, script/style dropped). This is the "Browser" for now: there is no network stack, so a real browser is not possible yet.
- Files: `#` deletes the selected file after a confirmation page (card only; the internal volume is read-only).

## 11. Flash kit (2026-12-18)
- `build/adc-kit/3-our-os.bin` was rebuilt: it has everything above (Home screens, control panel, shortcuts, SD writing, Music, launcher). The firmware now ends at 0x1994d4, so the copied range is 0x100000..0x19a000 (the rest was checked equal to the stock dump).
- SD writing is the riskiest new part for the card (not for the phone flash). Back up the card before the first test, and try `*`+OK on Home first.

## 12. Alarm (2026-12-18)
- Settings > Alarm: set hour and minute, OK turns it on, `*` in the editor turns it off. Saved with the settings (3 more bytes; old saves load).
- When the clock reaches the time, once: an "Alarm HH:MM" notice appears on Home and the screen lights up. **No sound yet**: audio still buzzes (see HARDWARE_RESEARCH.md). It only rings while the phone is running (no RTC wake from power-off). Not tested with a real clock: the emulator has none, only the editor was checked.
- Question: should the alarm also play a tone as soon as the buzzing is fixed, or vibrate? The board has no vibration motor that I know of.

## 13. Not done, and why (2026-12-18)
- Video player: design is Motion-JPEG AVI, video only at first (the baseline JPEG decoder of Music's album art can be reused; expect a few frames per second at 240x180), audio after the buzzing is fixed. Built 2026-12-22 on the hardware decoder, without sound (apps/video; speeds in docs/JPEG_HW.md).
- Real browser: needs a network stack (Wi-Fi/cellular) - not possible. Books reads local `.html` instead.
- USB mass storage, power bank, FM, Bluetooth, camera, cellular, IrDA: all need the physical phone for register traces or a try-and-see cycle, so I only did the research notes (`docs/HARDWARE_RESEARCH.md`). Cellular must never touch NV/IMEI data.
- Shortcuts inside apps and an app switcher: the OS only starts and stops apps, there is no suspended state. Needs kernel work (keep an app's RAM) that I did not want to land unattended.
- Books remembering its page needs SD writing proven on the phone first.

## 14. Hardware drafts (2026-12-18, second session)
- Branches: `hw-usb-msc`, `hw-audio-pa`, `hw-powerbank`, merged in `hw-drafts` (builds, host tests and emulator boot pass). `lvgl-ui` only got the docs
  (`docs/HARDWARE_RESEARCH.md`, "Second pass"). Merge the branches when you are happy with them.
- `build/adc-kit/4-drafts.bin` = `3-our-os.bin` plus the three drafts (same copy ranges, firmware ends 0x19aed4, rest checked equal to stock).
  What it can do to the phone: the PA choice runs when audio starts (ADC read; falls back to the old behaviour if the converter does not answer);
  USB storage only runs when you open Settings > USB storage; the power bank is inert (pin unknown). The phone's flash is never written by any of it.
- Test order I suggest: (1) open Hardware, note "Speaker ADC"; (2) play a song, listen; (3) Settings > USB storage with the cable plugged: tell me which state it reaches.
- Question: if the USB test shows nothing on the PC, are you OK doing one stock takeover trace for the USB LDO/clock registers? That is the cheapest way forward.
- Not drafted: FM (needs RF init values from a trace), camera (sensor unknown), Bluetooth/cellular (need firmware blobs and a branch of their own), IrDA (no hardware).

## No SD card (2026-12-20)

The phone boots and works without a card: `main.rs` no longer waits for one. The card is a `sc_fat::Removable` volume; if it does not
mount (no card, or not FAT32) every operation on it fails like a missing folder (`Error::NotFound`), `Storage::card_missing()` is
true, and the root still lists "Phone memory". Looking for an absent card takes about a second (CMD8 and ACMD41 time-outs), so it is
tried at boot and then only when the user opens the launcher, at most every 20 s (`Storage::retry_mount`); when a card turns up the
shell re-scans apps and pictures. Settings, contacts and the phone memory live in flash and do not need the card. Not done: a
cheap card-detect (the SDHCI present-state register at +0x24, bits 16-18, may work on this board; read it on the phone first), and
noticing a card that is removed while mounted (reads then fail with `Io`).
