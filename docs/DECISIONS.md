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
