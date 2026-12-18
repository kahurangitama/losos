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
