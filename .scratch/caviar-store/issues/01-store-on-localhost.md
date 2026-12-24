# 01: Caviar in the simulator, from localhost

**What to build:** the built-in store installs, updates and deletes signed apps from a folder served on this computer.

**Blocked by:** None.

**Status:** done, not committed

- [x] Packages carry a version, the lowest system and a signature; two keys, private ones outside the repository
- [x] One command signs the apps and builds the repository, another serves it on localhost only
- [x] List with updates first, page of an app, progress, cancel, resume, delete with a question
- [x] A foreign signature is refused and the installed version stays
- [x] A call or leaving the page pauses the download
- [x] Without a network the saved list is shown
- [x] The release firmware has no Caviar
