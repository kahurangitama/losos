# Targets
#   make test            host tests (ABI, FAT, packaging, end-to-end in the host simulator)
#   make sim             host simulator (PNG frames in build/sim)
#   make apps            build all apps for the device -> build/apps/*.cvr
#   make store           the app store from build/apps, signed (CAVIAR_KEY) -> build/store (docs/STORE.md)
#   make store-sim       the same with the apps the simulator can run -> build/store-sim
#   make store-serve     serve STORE (build/store-sim) on http://127.0.0.1:8017, for the simulator
#   make sdimg           FAT32 SD card image with /apps/*.cvr -> build/sd.img
#   make pinmap          pin-mux table from YOUR stock dump -> vendor/ergo/e281/src/pinmap.rs (gitignored)
#   make fw              e281 firmware -> build/e281.bin (+ size)
#   make fw-debug       same plus the USB debug console (feature usb-debug) -> build/e281-debug.bin; NEVER ship this one
#   make check-release  fail if build/e281.bin's ELF contains any debug-console code
#   make flash-bringup   same, with the staged bring-up firmware -> build/flash_bringup.bin
#   make emu-bringup    run the bring-up firmware in the emulator -> build/bringup.png
#   make plan[-bringup] list the flash sectors that change + range files (flashes nothing)
#   make flash           patch the stock flash dump with the firmware -> build/flash_e281.bin
#   make emu             boot build/flash_e281_emu.bin + build/sd.img in the sc6531efm emulator (window)
#   make emu-test        boot in the emulator and check the LCD for the menu/apps/keys flow
#   make emu-shot        headless boot, key script, screenshot -> build/shot.png
#
# The music app compiles C decoders: arm-none-eabi-gcc must be on PATH for `make apps`.
# STOCK_FLASH: your own Ergo E281 dump (not distributed here). EMU: the sc6531efm emulator, built in emu/sc6531.
CARGO      ?= cargo
TARGET      = thumbv5te-none-eabi
BUILD_STD   = -Z build-std=core -Z build-std-features=compiler-builtins-mem
# ROMS: space-separated list of file=NAME.NES (8.3) to put in /roms on the test SD image (your own dumps).
ROMS        ?=
STOCK_FLASH ?= $(HOME)/gigos/flash.bin
EMU         ?= emu/sc6531/target/release/sc6531efm
KEYS        ?= 8:60000000:300000,15:62000000:300000,8:64000000:300000
STOP_US     ?= 70000000
BRINGUP_STOP_US ?= 120000000
APPS         = books browser mail calculator calendar clock keys files radio
FAST_APPS    = nes gb music gallery video demo3d racer kingdoms ember camera recorder

# Files of the languages, named by their code; used by several rules below
LANGS        = $(basename $(notdir $(wildcard lang/*.txt)))
INPUTS       = $(basename $(notdir $(wildcard lang/input/*.txt)))
.PHONY: FORCE fw-compact installer installer-test exts bundled store store-sim store-serve lang input fw-debug check-release test sim apps sdimg pinmap fw fw-emu flash-emu flash flash-bringup emu-bringup plan plan-bringup emu emu-shot
test:
	$(CARGO) test

# The web installer (it only reads): build/installer on http://localhost:8765 - browsers allow USB there and on https only.
installer:
	sh tools/installer/build.sh
	@echo "Open http://localhost:8765 in Chrome or Edge. Ctrl+C stops it."
	python3 -m http.server 8765 --bind 127.0.0.1 --directory build/installer
installer-test:
	sh tools/installer/build.sh
	node --test tools/installer/test/phone.test.mjs tools/installer/test/share.test.mjs

sim:
	mkdir -p build/sim build/sdcard/apps
	$(CARGO) run -q -p mkapp -- sim --meta apps/keys/metadata.json --index 0 -o build/sdcard/apps/keys.cvr
	$(CARGO) run -q -p dev-sim -- --sdcard build/sdcard --keys "snap,ok,up,up,snap,end,snap" --out build/sim

# Apps are position independent (-pie, relocation-model=pic); mkapp turns the ELF into a .cvr package (docs/CAVIAR.md).
apps:
	mkdir -p build/apps
	for a in $(APPS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic" $(CARGO) build -p app-$$a --features device --bin $$a \
	    --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/app || exit 1; \
	done
	for a in $(FAST_APPS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic -C target-feature=-thumb-mode" $(CARGO) build -p app-$$a --features device --bin $$a \
	    --profile fast --target $(TARGET) $(BUILD_STD) --target-dir build/target/appfast || exit 1; \
	  cp build/target/appfast/$(TARGET)/fast/$$a build/apps/$$a.elf; \
	done
	for a in $(APPS); do \
	  cp build/target/app/$(TARGET)/release/$$a build/apps/$$a.elf; \
	done
	for a in $(APPS) $(FAST_APPS); do \
	  $(CARGO) run -q -p mkapp -- elf --meta apps/$$a/metadata.json build/apps/$$a.elf -o build/apps/$$a.cvr || exit 1; \
	done

# Extensions (docs/dist/CAVIAR.ai.md): code like apps, or a package around a file of `make lang` and `make input`.
CODE_EXTS    = wallpapers
# the same, built for speed
FAST_EXTS    = synth
DATA_EXTS    = $(LANGS:%=lang-%) $(INPUTS:%=input-%)
exts: lang input
	mkdir -p build/exts
	for a in $(CODE_EXTS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic" $(CARGO) build -p ext-$$a --features device --bin $$a \
	    --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/app || exit 1; \
	  cp build/target/app/$(TARGET)/release/$$a build/exts/$$a.elf; \
	  $(CARGO) run -q -p mkapp -- elf --meta ext/$$a/metadata.json build/exts/$$a.elf -o build/exts/$$a.cvr || exit 1; \
	done
	for a in $(FAST_EXTS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic -C target-feature=-thumb-mode" $(CARGO) build -p ext-$$a --features device --bin $$a \
	    --profile fast --target $(TARGET) $(BUILD_STD) --target-dir build/target/appfast || exit 1; \
	  cp build/target/appfast/$(TARGET)/fast/$$a build/exts/$$a.elf; \
	  $(CARGO) run -q -p mkapp -- elf --meta ext/$$a/metadata.json build/exts/$$a.elf -o build/exts/$$a.cvr || exit 1; \
	done
	for l in $(LANGS); do $(CARGO) run -q -p mkapp -- data --meta ext/lang-$$l/metadata.json build/lang/$$l.lng -o build/exts/lang-$$l.cvr || exit 1; done
	for l in $(INPUTS); do $(CARGO) run -q -p mkapp -- data --meta ext/input-$$l/metadata.json build/input/$$l.inp -o build/exts/input-$$l.cvr || exit 1; done

# The apps that are in the firmware itself (vendor/ergo/e281/build.rs) and work without a card.
BUNDLED      =
bundled:
	$(if $(BUNDLED),$(MAKE) apps APPS="$(BUNDLED)" FAST_APPS=)

# The app store (docs/STORE.md). The key stays outside the repository.
CAVIAR_KEY  ?= $(HOME)/.config/caviar/main.pem
STORE       ?= build/store-sim
store:
	$(CARGO) run -q -p mkapp -- store --key $(CAVIAR_KEY) --meta apps --meta ext $(foreach a,$(APPS) $(FAST_APPS),build/apps/$(a).cvr) $(foreach e,$(CODE_EXTS) $(FAST_EXTS) $(DATA_EXTS),build/exts/$(e).cvr) -o build/store/2
# app=its place in NATIVE_APPS of the simulator
SIM_APPS     = keys=0 radio=2 files=3 recorder=5 video=6 camera=7 browser=9 mail=12 ember=13
store-sim:
	mkdir -p build/store-sim/cvr
	for a in $(SIM_APPS); do \
	  $(CARGO) run -q -p mkapp -- sim --meta apps/$${a%=*}/metadata.json --index $${a#*=} -o build/store-sim/cvr/$${a%=*}.cvr || exit 1; \
	done
	$(CARGO) run -q -p mkapp -- store --key $(CAVIAR_KEY) --meta apps $(foreach a,$(SIM_APPS),build/store-sim/cvr/$(firstword $(subst =, ,$(a))).cvr) -o build/store-sim
store-serve:
	$(CARGO) run -q -p mkapp -- serve $(STORE)

# Interface languages: every lang/*.txt becomes a pack for an extension (docs/LANGUAGES.md).
lang:
	mkdir -p build/lang
	for l in $(LANGS); do $(CARGO) run -q -p mkapp -- lang lang/$$l.txt -o build/lang/$$l.lng || exit 1; done

# Text entry: every lang/input/*.txt becomes a module for an extension. T9 needs the words from tools/fetch_words.py.
input:
	mkdir -p build/input
	for l in $(INPUTS); do w=lang/words/$$l.txt; [ -f $$w ] || { echo "$$w is missing (tools/fetch_words.py): no T9"; w=/dev/null; }; \
	  $(CARGO) run -q -p mkapp -- input lang/input/$$l.txt -w $$w -o build/input/$$l.inp || exit 1; done

sdimg: apps exts
	$(CARGO) run -q -p mkapp -- image -o build/sd.img $(foreach e,$(CODE_EXTS) $(FAST_EXTS) $(DATA_EXTS),--pic build/exts/$(e).cvr=EXT/$(e).cvr) $(foreach a,$(APPS) $(FAST_APPS),build/apps/$(a).cvr) $(foreach r,$(ROMS),--rom $(r))

pinmap: vendor/ergo/e281/src/pinmap.rs
vendor/ergo/e281/src/pinmap.rs:
	$(CARGO) run -q -p mkapp -- pinmap --orig $(STOCK_FLASH) -o $@

# Boot splash version: "<version>[-<TAG>].<build number>". The number goes up with every real firmware build (tools/next_build.sh);
# emulator images carry the tag "emu". Example: make flash TAG=beta  ->  0.3.0-beta.0007
TAG ?=
export OS_TAG = $(TAG)

# The release firmware: with Caviar, without the USB console
fw: vendor/ergo/e281/src/pinmap.rs bundled
	./tools/next_build.sh
	mkdir -p build
	$(CARGO) build -p dev-e281 --features store --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/e281 build/e281.bin
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/bringup build/bringup.bin
	arm-none-eabi-size build/target/$(TARGET)/release/e281 build/target/$(TARGET)/release/bringup
	python3 -B tools/ramgaps.py build/target/$(TARGET)/release/e281
	./tools/check_release.sh build/target/$(TARGET)/release/e281 build/e281.bin

# The same for phones with a small display: one image for each size, with the small design instead of the large one. They need the passport of
# a phone (tools/installer).
SMALL = 128x160 120x160 160x128
fw-compact: $(SMALL:%=build/e281-%.bin)
build/e281-%.bin: vendor/ergo/e281/src/pinmap.rs bundled FORCE
	mkdir -p build
	$(CARGO) build -q -p dev-e281 --bin e281 --features store,$(if $(filter 128x160,$*),compact,s$*) --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/s$*
	arm-none-eabi-objcopy -O binary build/target/s$*/$(TARGET)/release/e281 $@
	./tools/check_release.sh build/target/s$*/$(TARGET)/release/e281 $@
FORCE:

# Debug artifact: separate target dir so the release build is never contaminated by the feature.
DEBUG_DIR = build/target/debug-console
fw-debug: vendor/ergo/e281/src/pinmap.rs bundled
	./tools/next_build.sh
	mkdir -p build
	OS_TAG=dbg $(CARGO) build -p dev-e281 --bin e281 --features usb-debug --release --target $(TARGET) $(BUILD_STD) --target-dir $(DEBUG_DIR)
	arm-none-eabi-objcopy -O binary $(DEBUG_DIR)/$(TARGET)/release/e281 build/e281-debug.bin

# Release must carry nothing that only developers need: `fw` fails otherwise, see tools/check_release.sh.
check-release: fw

flash: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/e281.bin --at 0x100000 -o build/flash_e281.bin

fw-emu: export OS_TAG = emu
fw-emu: bundled
	mkdir -p build
	$(CARGO) build -p dev-e281 --bin e281 --features emu-end --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/emu
	arm-none-eabi-objcopy -O binary build/target/emu/$(TARGET)/release/e281 build/e281_emu.bin

# emulator image: same firmware plus the idx-30 -> END alias (the emulator has no power key)
flash-emu: fw-emu
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/e281_emu.bin --at 0x100000 -o build/flash_e281_emu.bin

flash-bringup: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/bringup.bin --at 0x100000 -o build/flash_bringup.bin

plan: flash
	$(CARGO) run -q -p mkapp -- plan --orig $(STOCK_FLASH) --new build/flash_e281.bin -o build/plan

plan-bringup: flash-bringup
	$(CARGO) run -q -p mkapp -- plan --orig $(STOCK_FLASH) --new build/flash_bringup.bin -o build/plan-bringup

emu: flash-emu sdimg
	SDCARD=build/sd.img QUIET=1 GUI=1 $(EMU) build/flash_e281_emu.bin 100000000000

emu-shot: flash-emu sdimg
	SDCARD=build/sd.img QUIET=1 KEYS="$(KEYS)" STOP_US=$(STOP_US) SHOT=build/shot.ppm $(EMU) build/flash_e281_emu.bin 100000000000
	python3 -I emu/sc6531/tools/ppm2png.py build/shot.ppm build/shot.png

emu-bringup: flash-bringup sdimg
	SDCARD=build/sd.img QUIET=1 STOP_US=$(BRINGUP_STOP_US) SHOT=build/bringup.ppm $(EMU) build/flash_bringup.bin 100000000000
	python3 -I emu/sc6531/tools/ppm2png.py build/bringup.ppm build/bringup.png

# EXPERIMENTAL camera capture hook (docs/CAMERA.md E-013): the stock firmware boots normally; at the first watchdog
# kick during a live camera preview it freezes, writes a camera record to flash sector 0x3a7000 and blinks the backlight.
CAMHOOK_ELF = build/target/camhook/$(TARGET)/release/stockhook
flash-camhook:
	mkdir -p build
	$(CARGO) build -p dev-e281-hook --features camhook --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/camhook
	arm-none-eabi-objcopy -O binary $(CAMHOOK_ELF) build/camhook.bin
	test $$(stat -f %z build/camhook.bin) -le 14176 # 0x3a7000 - 0x3a38a0: must stay below the record sector
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/camhook.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm $(CAMHOOK_ELF) | awk '/ adi_hook$$/{print $$1}') -o build/flash_camhook.bin

# Host preview of the shell's screens (PPM files)
.PHONY: ui-preview
ui-preview:
	mkdir -p build/ui-preview
	$(CARGO) run -q -p sc-shell --example preview -- build/ui-preview
