# 04: Any number of apps in the menu, Files in the firmware

**What to build:** the menu shows every app of the card, however many there are; Files is there without a card.

**Blocked by:** None

**Status:** done on the computer and in the emulator (2026-12-24); not yet on the phone

- [x] The page on show and its neighbours are in memory, at most 36 tiles; the rest is in `/apps/MENU.IDX`
- [x] 1300 apps in the grid: the last page is shown, its app starts, End comes back to it (simulator)
- [x] The list layout with 60 apps (simulator). It ends at 1170 rows; the grid does not
- [x] An unchanged card is not read again package by package
- [x] Files starts from the firmware with no copy on the card (emulator)
- [ ] On the phone: the tiles of Browser and Clock appear; opening the menu and turning pages is as quick as before

Limits: about 3,200 apps (memory to make the index); the store's list holds 46 (`MAX_APPS`).
