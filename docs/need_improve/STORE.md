# Caviar, the app store

A built-in page of the shell that installs, updates and deletes apps from a repository on the internet. The repository is a folder of plain files; the phone compares its list with the apps in `/apps`.

**State:** works on the phone over GPRS with HTTPS (test build with the feature `store`, 2026-12-24) and in the simulator over plain HTTP from `localhost`. The feature is off by default; the release build does not have it yet.

## The repository

`make store` (device apps) or `make store-sim` (apps the simulator can run) signs the packages and writes:

| File | What |
|---|---|
| `en.txt`, `uk.txt` | The list, one per language; other languages get `en.txt` |
| `icons.bin` | The 24x24 icons in the order of the list, LZMA |
| `apps/<id>-<version>.cvr` | Signed packages |

A list is `CAVIAR 1 <CRC-32 of icons.bin, hex>`, then a line per app with tabs between `id`, `version`, `min_os`, `size`, `permissions` (hex), `name` and `about`, then `end`. At most 46 apps and 12 KB. Version, lowest system and texts come from `apps/*/metadata.json`. A changed app needs a new version, otherwise phones do not see an update (the command warns).

The list is not signed. A false list can hide an app or describe it wrongly, but cannot install anything: the package has its own signature.

**Published:** <https://kahurangitama.github.io/caviar/>, from the repository `kahurangitama/caviar` (GitHub Pages, branch `main`). To publish: `make apps store`, copy `build/store` over a clone of it, commit, push; it is live in about a minute. No firmware reads it yet.

## Keys

Packages carry an Ed25519 signature over the whole file (`docs/CAVIAR.md`). The firmware knows two public keys, `os/store/keys/main.pub` and `spare.pub`. The private ones are outside the repository (`~/.config/caviar`, `CAVIAR_KEY=` chooses another); the spare one belongs on another medium. Packages copied to the card by hand need no signature.

## On the phone

- Loading the list starts when the page is opened, an installation when its key is pressed. Nothing runs in the background: Back, End and an incoming call stop a download, and it goes on from there the next time.
- A package is downloaded to `/apps/<CRC>.PRT`. Free space is checked first; signature, id, version and size are checked before it replaces the installed file.
- `/STORE` on the card keeps the last list and the icons, for when there is no network.
- An app for a later system says so and cannot be installed.
- Deleting removes the package only; the app's data stays on the card. An app of the firmware cannot be deleted; a newer version from the store goes to the card and is used instead.

## Code

`os/store` (list, signature, installation) · `os/shell/src/caviar.rs` (pages, `serve`) · `http_get`, `http_poll`, `http_stop` in `os/hal` (the seam where HTTPS will come in) · `tools/mkapp/src/store.rs` (building and serving).

## Trying it

```
make store-sim && make store-serve      # serves 127.0.0.1:8017 until Ctrl-C
cd tools/sim && cargo run -- --sdcard DIR --keys "wait500,softl,wait500,5,wait1500,snap" --out OUT
```

The digit is the place of the Caviar tile, which depends on the apps on the card. Tests: `cargo test -p sc-store`, and `cargo test --test store` in `tools/sim`.
