# Targets
#   make test            host tests (ABI, FAT, packaging, end-to-end in the host simulator)
#   make sim             host simulator (PNG frames in build/sim)
#   make apps            build all apps for the device -> build/apps/*.sexy
#   make sdimg           FAT32 SD card image with /apps/*.sexy -> build/sd.img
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
# STOCK_FLASH: your own Ergo E281 dump (not distributed here). EMU: sc6531efm checkout.
CARGO      ?= cargo
TARGET      = thumbv5te-none-eabi
BUILD_STD   = -Z build-std=core -Z build-std-features=compiler-builtins-mem
# ROMS: space-separated list of file=NAME.NES (8.3) to put in /roms on the test SD image (your own dumps).
ROMS        ?=
STOCK_FLASH ?= $(HOME)/gigos/flash.bin
EMU         ?= $(HOME)/sc6531efm/target/release/sc6531efm
KEYS        ?= 8:60000000:300000,15:62000000:300000,8:64000000:300000
STOP_US     ?= 70000000
BRINGUP_STOP_US ?= 120000000
APPS         = books calculator calendar clock counter keys files radio
FAST_APPS    = nes gb music gallery video demo3d racer camera recorder

.PHONY: lang input fw-debug check-release test sim apps sdimg pinmap fw fw-emu flash-emu flash flash-bringup flash-audiolab fw-audiohook flash-audiohook flash-audiohook-open flash-audiohook-wide flash-audiohook-selftest emu-bringup plan plan-bringup emu emu-shot
test:
	$(CARGO) test

sim:
	mkdir -p build/sim build/sdcard/apps
	$(CARGO) run -q -p mkapp -- sim --meta apps/counter/metadata.json --index 0 -o build/sdcard/apps/counter.sexy
	$(CARGO) run -q -p dev-sim -- --sdcard build/sdcard --keys "snap,ok,up,up,snap,end,snap" --out build/sim

# Apps are position independent (-pie, relocation-model=pic); mkapp turns the ELF into a .sexy package (docs/SEXY.md).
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
	  $(CARGO) run -q -p mkapp -- elf --meta apps/$$a/metadata.json build/apps/$$a.elf -o build/apps/$$a.sexy || exit 1; \
	done

# Interface languages: every lang/*.txt becomes a pack for /lang on the card (docs/LANGUAGES.md).
LANGS        = $(basename $(notdir $(wildcard lang/*.txt)))
lang:
	mkdir -p build/lang
	for l in $(LANGS); do $(CARGO) run -q -p mkapp -- lang lang/$$l.txt -o build/lang/$$l.lng || exit 1; done

# Text entry: every lang/input/*.txt becomes a module for /input on the card. T9 needs the words from tools/fetch_words.py.
INPUTS       = $(basename $(notdir $(wildcard lang/input/*.txt)))
input:
	mkdir -p build/input
	for l in $(INPUTS); do w=build/words/$$l.txt; [ -f $$w ] || { echo "$$w is missing (tools/fetch_words.py): no T9"; w=/dev/null; }; \
	  $(CARGO) run -q -p mkapp -- input lang/input/$$l.txt -w $$w -o build/input/$$l.inp || exit 1; done

sdimg: apps lang input
	$(CARGO) run -q -p mkapp -- image -o build/sd.img $(foreach l,$(LANGS),--pic build/lang/$(l).lng=LANG/$(l).lng) $(foreach l,$(INPUTS),--pic build/input/$(l).inp=INPUT/$(l).inp) $(foreach a,$(APPS) $(FAST_APPS),build/apps/$(a).sexy) $(foreach r,$(ROMS),--rom $(r))

pinmap: vendor/ergo/e281/src/pinmap.rs
vendor/ergo/e281/src/pinmap.rs:
	$(CARGO) run -q -p mkapp -- pinmap --orig $(STOCK_FLASH) -o $@

# Boot splash version: "<version>[-<TAG>].<build number>". The number goes up with every real firmware build (tools/next_build.sh);
# emulator images carry the tag "emu". Example: make flash TAG=beta  ->  0.3.0-beta.0007
TAG ?=
export OS_TAG = $(TAG)

fw: vendor/ergo/e281/src/pinmap.rs
	./tools/next_build.sh
	mkdir -p build
	$(CARGO) build -p dev-e281 --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/e281 build/e281.bin
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/bringup build/bringup.bin
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/audiolab build/audiolab.bin
	arm-none-eabi-size build/target/$(TARGET)/release/e281 build/target/$(TARGET)/release/bringup build/target/$(TARGET)/release/audiolab

# Debug artifact: separate target dir so the release build is never contaminated by the feature.
DEBUG_DIR = build/target/debug-console
fw-debug: vendor/ergo/e281/src/pinmap.rs
	./tools/next_build.sh
	mkdir -p build
	OS_TAG=dbg $(CARGO) build -p dev-e281 --bin e281 --features usb-debug --release --target $(TARGET) $(BUILD_STD) --target-dir $(DEBUG_DIR)
	arm-none-eabi-objcopy -O binary $(DEBUG_DIR)/$(TARGET)/release/e281 build/e281-debug.bin

# Release must carry no debug console: symbols and the protocol magic are searched in the ELF and the raw image.
check-release: fw
	./tools/check_release.sh build/target/$(TARGET)/release/e281 build/e281.bin

flash: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/e281.bin --at 0x100000 -o build/flash_e281.bin

fw-emu: export OS_TAG = emu
fw-emu:
	mkdir -p build
	$(CARGO) build -p dev-e281 --bin e281 --features emu-end --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/emu
	arm-none-eabi-objcopy -O binary build/target/emu/$(TARGET)/release/e281 build/e281_emu.bin

# emulator image: same firmware plus the idx-30 -> END alias (the emulator has no power key)
flash-emu: fw-emu
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/e281_emu.bin --at 0x100000 -o build/flash_e281_emu.bin

flash-audiolab: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiolab.bin --at 0x100000 -o build/flash_audiolab.bin

# EXPERIMENTAL: vendor firmware boots normally; the first alarm/playback freezes it and shows the audio registers.
fw-audiohook:
	mkdir -p build
	$(CARGO) build -p dev-e281-hook --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary build/target/$(TARGET)/release/audiohook build/audiohook.bin
	arm-none-eabi-size build/target/$(TARGET)/release/audiohook

flash-audiohook: fw-audiohook
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiohook.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm build/target/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o build/flash_audiohook.bin

# Proves the detour itself: freezes on the very first ADI write (right after power-on).
flash-audiohook-selftest:
	$(CARGO) build -p dev-e281-hook --features selftest --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/hooktest
	arm-none-eabi-objcopy -O binary build/target/hooktest/$(TARGET)/release/audiohook build/audiohook_selftest.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiohook_selftest.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm build/target/hooktest/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o build/flash_audiohook_selftest.bin

# Wider trigger: first ADI write anywhere in the Aud_dig/Aud_ana windows.
flash-audiohook-wide:
	$(CARGO) build -p dev-e281-hook --features wide --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/hookwide
	arm-none-eabi-objcopy -O binary build/target/hookwide/$(TARGET)/release/audiohook build/audiohook_wide.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiohook_wide.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm build/target/hookwide/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o build/flash_audiohook_wide.bin

# Trigger: vendor codec open (non-zero write to Aud_dig 0x12b8).
flash-audiohook-open:
	$(CARGO) build -p dev-e281-hook --features open --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/hookopen
	arm-none-eabi-objcopy -O binary build/target/hookopen/$(TARGET)/release/audiohook build/audiohook_open.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiohook_open.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm build/target/hookopen/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o build/flash_audiohook_open.bin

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
	python3 -I $(HOME)/sc6531efm/tools/ppm2png.py build/shot.ppm build/shot.png

emu-bringup: flash-bringup sdimg
	SDCARD=build/sd.img QUIET=1 STOP_US=$(BRINGUP_STOP_US) SHOT=build/bringup.ppm $(EMU) build/flash_bringup.bin 100000000000
	python3 -I $(HOME)/sc6531efm/tools/ppm2png.py build/bringup.ppm build/bringup.png

# EXPERIMENTAL camera capture hook (docs/CAMERA.md E-013): the stock firmware boots normally; at the first watchdog
# kick during a live camera preview it freezes, writes a camera record to flash sector 0x3a7000 and blinks the backlight.
CAMHOOK_ELF = build/target/camhook/$(TARGET)/release/audiohook
flash-camhook:
	mkdir -p build
	$(CARGO) build -p dev-e281-hook --features camhook --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/camhook
	arm-none-eabi-objcopy -O binary $(CAMHOOK_ELF) build/camhook.bin
	test $$(stat -f %z build/camhook.bin) -le 14176 # 0x3a7000 - 0x3a38a0: must stay below the record sector
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/camhook.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm $(CAMHOOK_ELF) | awk '/ adi_hook$$/{print $$1}') -o build/flash_camhook.bin

# Stock firmware boots and plays normally; when it first switches the speaker amp off, we take over and beep.
HOOK_FEATURE ?= takeover
flash-audiohook-takeover:
	$(CARGO) build -p dev-e281-hook --features $(HOOK_FEATURE) --release --target $(TARGET) $(BUILD_STD) --target-dir build/target/hook-$(HOOK_FEATURE)
	arm-none-eabi-objcopy -O binary build/target/hook-$(HOOK_FEATURE)/$(TARGET)/release/audiohook build/audiohook_$(HOOK_FEATURE).bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw build/audiohook_$(HOOK_FEATURE).bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm build/target/hook-$(HOOK_FEATURE)/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o build/flash_audiohook_$(HOOK_FEATURE).bin

# Host preview of the shell's screens (PPM files)
.PHONY: ui-preview
ui-preview:
	mkdir -p build/ui-preview
	$(CARGO) run -q -p sc-shell --example preview -- build/ui-preview
