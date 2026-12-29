#!/bin/sh
# The website with the installer in build/public: what the workflow .github/workflows/pages.yml publishes. Everything in it comes from the
# sources in the repository: the images have neither the Bluetooth nor the modem part of the vendor (both stay off on other phones anyway),
# and no table of pins: the page gives each image the passport of the phone.
set -eu
cd "$(dirname "$0")/../.."
export BT_BLOB_DIR=/nonexistent DSP_PATCH=/nonexistent
t=thumbv5te-none-eabi; to=build/target/public; work=build/public-images; site=build/public
rm -rf "$site" "$work"; mkdir -p "$site" "$work"
pins=vendor/ergo/e281/src/pinmap.rs
[ -f "$pins" ] || echo 'pub static PINMAP: [(u32, u32); 0] = [];' > "$pins"
[ -f .build_number ] || git rev-list --count HEAD > .build_number 2>/dev/null || echo 0 > .build_number
for s in 240x320 128x160 120x160 160x128; do
    case $s in 240x320) f=store;; 128x160) f=store,compact;; *) f=store,s$s;; esac
    cargo build -q -p dev-e281 --bin e281 --features "$f" --release --target $t -Z build-std=core -Z build-std-features=compiler-builtins-mem --target-dir $to
    arm-none-eabi-objcopy -O binary $to/$t/release/e281 "$work/e281-$s.bin"
    ./tools/check_release.sh $to/$t/release/e281 "$work/e281-$s.bin"
done
# nothing of the vendor's went in: what the build took for its parts is empty
python3 - $to <<'P'
import pathlib, sys
parts = [p for n in ("blob_a.bin", "blob_b.bin", "dsp_patch.bin") for p in pathlib.Path(sys.argv[1]).rglob(n)]
assert len(parts) >= 3 and not any(any(p.read_bytes()) for p in parts), "a part of the vendor's software would be published"
P
cp -R site/. "$site/"
# the page names the version that is in the images
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s|<b id=\"version\">[^<]*<|<b id=\"version\">$v<|" site/index.html > "$site/index.html"
grep -q "<b id=\"version\">[0-9][0-9.]*<" "$site/index.html" || { echo "the page does not name the version" >&2; exit 1; }
IMAGES=$work OUT=$site/install sh tools/installer/build.sh
rm -f "$site"/*.elf # for looking at, not for the website
