# 03: Caviar on the phone over GPRS

**What to build:** the store on the phone installs an app from the public repository.

**Blocked by:** 02; platform-coverage 15 (stable GPRS). Traffic needs the owner's yes.

**Status:** works on the phone from the public repository (build `20261224-142935-d377ef92`, owner's report, 2026-12-24)

- [x] The repository is on GitHub Pages in a repository of its own (`kahurangitama/caviar`, 17 apps, 2026-12-24)
- [x] An app is installed over GPRS: Browser new, Clock updated; both files are on the card
- [ ] Also after a break in the middle
- [ ] An installed app gets its tile. Missing in that build: a rename on the card kept the old short name, so the installed `clock.cvr` was still `XXXXXXXX.PRT` for the scan, which asks for short names. Fixed in `os/fat` (the rename, and the listing for cards written before) with tests that reproduce it. The scan's limit of 32 `.cvr` names, suspected first, is gone too. Not yet on the phone
- [x] Caviar is in the release build
