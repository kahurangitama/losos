# Targets
#   make test            host tests (ABI, FAT, packaging, end-to-end in the host simulator)
#   make sim             host simulator (PNG frames in out/sim)
#   make apps            build all apps for the device -> out/apps/*.sexy
#   make sdimg           FAT32 SD card image with /apps/*.sexy -> out/sd.img
#   make pinmap          pin-mux table from YOUR stock dump -> devices/e281/src/pinmap.rs (gitignored)
#   make fw              e281 firmware -> out/e281.bin (+ size)
#   make flash-bringup   same, with the staged bring-up firmware -> out/flash_bringup.bin
#   make emu-bringup    run the bring-up firmware in the emulator -> out/bringup.png
#   make plan[-bringup] list the flash sectors that change + range files (flashes nothing)
#   make flash           patch the stock flash dump with the firmware -> out/flash_e281.bin
#   make emu             boot out/flash_e281_emu.bin + out/sd.img in the sc6531efm emulator (window)
#   make emu-test        boot in the emulator and check the LCD for the menu/apps/keys flow
#   make emu-shot        headless boot, key script, screenshot -> out/shot.png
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
APPS         = books calculator calendar clock counter keys files
FAST_APPS    = nes gb music gallery

.PHONY: test sim apps sdimg pinmap fw fw-emu flash-emu flash flash-bringup flash-audiolab fw-audiohook flash-audiohook flash-audiohook-open flash-audiohook-wide flash-audiohook-selftest emu-bringup plan plan-bringup emu emu-shot emu-test
test:
	$(CARGO) test

sim:
	mkdir -p out/sim sdcard/apps
	$(CARGO) run -q -p mkapp -- sim --meta apps/counter/metadata.json --index 0 -o sdcard/apps/counter.sexy
	$(CARGO) run -q -p dev-sim -- --sdcard sdcard --keys "snap,ok,up,up,snap,end,snap" --out out/sim

# Apps are position independent (-pie, relocation-model=pic); mkapp turns the ELF into a .sexy package (docs/SEXY.md).
apps:
	mkdir -p out/apps
	for a in $(APPS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic" $(CARGO) build -p app-$$a --features device --bin $$a \
	    --release --target $(TARGET) $(BUILD_STD) --target-dir target/app || exit 1; \
	done
	for a in $(FAST_APPS); do \
	  RUSTFLAGS="-C target-cpu=arm926ej-s -C relocation-model=pic -C target-feature=-thumb-mode" $(CARGO) build -p app-$$a --features device --bin $$a \
	    --profile fast --target $(TARGET) $(BUILD_STD) --target-dir target/appfast || exit 1; \
	  cp target/appfast/$(TARGET)/fast/$$a out/apps/$$a.elf; \
	done
	for a in $(APPS); do \
	  cp target/app/$(TARGET)/release/$$a out/apps/$$a.elf; \
	done
	for a in $(APPS) $(FAST_APPS); do \
	  $(CARGO) run -q -p mkapp -- elf --meta apps/$$a/metadata.json out/apps/$$a.elf -o out/apps/$$a.sexy || exit 1; \
	done

sdimg: apps
	$(CARGO) run -q -p mkapp -- image -o out/sd.img $(foreach a,$(APPS) $(FAST_APPS),out/apps/$(a).sexy) $(foreach r,$(ROMS),--rom $(r))

pinmap: devices/e281/src/pinmap.rs
devices/e281/src/pinmap.rs:
	$(CARGO) run -q -p mkapp -- pinmap --orig $(STOCK_FLASH) -o $@

fw: devices/e281/src/pinmap.rs
	mkdir -p out
	$(CARGO) build -p dev-e281 --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/e281 out/e281.bin
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/bringup out/bringup.bin
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/audiolab out/audiolab.bin
	arm-none-eabi-size target/$(TARGET)/release/e281 target/$(TARGET)/release/bringup target/$(TARGET)/release/audiolab

flash: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281.bin --at 0x100000 -o out/flash_e281.bin

fw-emu:
	mkdir -p out
	$(CARGO) build -p dev-e281 --bin e281 --features emu-end --release --target $(TARGET) $(BUILD_STD) --target-dir target/emu
	arm-none-eabi-objcopy -O binary target/emu/$(TARGET)/release/e281 out/e281_emu.bin

# emulator image: same firmware plus the idx-30 -> END alias (the emulator has no power key)
flash-emu: fw-emu
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281_emu.bin --at 0x100000 -o out/flash_e281_emu.bin

flash-audiolab: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiolab.bin --at 0x100000 -o out/flash_audiolab.bin

# EXPERIMENTAL: vendor firmware boots normally; the first alarm/playback freezes it and shows the audio registers.
fw-audiohook:
	mkdir -p out
	$(CARGO) build -p dev-e281-hook --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/audiohook out/audiohook.bin
	arm-none-eabi-size target/$(TARGET)/release/audiohook

flash-audiohook: fw-audiohook
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiohook.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm target/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o out/flash_audiohook.bin

# Proves the detour itself: freezes on the very first ADI write (right after power-on).
flash-audiohook-selftest:
	$(CARGO) build -p dev-e281-hook --features selftest --release --target $(TARGET) $(BUILD_STD) --target-dir target/hooktest
	arm-none-eabi-objcopy -O binary target/hooktest/$(TARGET)/release/audiohook out/audiohook_selftest.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiohook_selftest.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm target/hooktest/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o out/flash_audiohook_selftest.bin

# Wider trigger: first ADI write anywhere in the Aud_dig/Aud_ana windows.
flash-audiohook-wide:
	$(CARGO) build -p dev-e281-hook --features wide --release --target $(TARGET) $(BUILD_STD) --target-dir target/hookwide
	arm-none-eabi-objcopy -O binary target/hookwide/$(TARGET)/release/audiohook out/audiohook_wide.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiohook_wide.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm target/hookwide/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o out/flash_audiohook_wide.bin

# Trigger: vendor codec open (non-zero write to Aud_dig 0x12b8).
flash-audiohook-open:
	$(CARGO) build -p dev-e281-hook --features open --release --target $(TARGET) $(BUILD_STD) --target-dir target/hookopen
	arm-none-eabi-objcopy -O binary target/hookopen/$(TARGET)/release/audiohook out/audiohook_open.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiohook_open.bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm target/hookopen/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o out/flash_audiohook_open.bin

flash-bringup: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/bringup.bin --at 0x100000 -o out/flash_bringup.bin

plan: flash
	$(CARGO) run -q -p mkapp -- plan --orig $(STOCK_FLASH) --new out/flash_e281.bin -o out/plan

plan-bringup: flash-bringup
	$(CARGO) run -q -p mkapp -- plan --orig $(STOCK_FLASH) --new out/flash_bringup.bin -o out/plan-bringup

emu: flash-emu sdimg
	SDCARD=out/sd.img QUIET=1 GUI=1 $(EMU) out/flash_e281_emu.bin 100000000000

emu-shot: flash-emu sdimg
	SDCARD=out/sd.img QUIET=1 KEYS="$(KEYS)" STOP_US=$(STOP_US) SHOT=out/shot.ppm $(EMU) out/flash_e281_emu.bin 100000000000
	python3 -I $(HOME)/sc6531efm/tools/ppm2png.py out/shot.ppm out/shot.png

# The scenarios press keys by position in the launcher, so they run on a card with the original apps only.
TEST_APPS    = calculator calendar counter keys files
sdimg-test: apps
	$(CARGO) run -q -p mkapp -- image -o out/sd-test.img $(foreach a,$(TEST_APPS) $(FAST_APPS),out/apps/$(a).sexy)

emu-test: flash-emu sdimg-test
	mkdir -p out/emu
	python3 -I tools/emu_test.py $(EMU) out/flash_e281_emu.bin out/sd-test.img out/emu

emu-bringup: flash-bringup sdimg
	SDCARD=out/sd.img QUIET=1 STOP_US=$(BRINGUP_STOP_US) SHOT=out/bringup.ppm $(EMU) out/flash_bringup.bin 100000000000
	python3 -I $(HOME)/sc6531efm/tools/ppm2png.py out/bringup.ppm out/bringup.png

# Stock firmware boots and plays normally; when it first switches the speaker amp off, we take over and beep.
HOOK_FEATURE ?= takeover
flash-audiohook-takeover:
	$(CARGO) build -p dev-e281-hook --features $(HOOK_FEATURE) --release --target $(TARGET) $(BUILD_STD) --target-dir target/hook-$(HOOK_FEATURE)
	arm-none-eabi-objcopy -O binary target/hook-$(HOOK_FEATURE)/$(TARGET)/release/audiohook out/audiohook_$(HOOK_FEATURE).bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/audiohook_$(HOOK_FEATURE).bin --at 0x3a38a0 \
	    --adi-hook-stub 0x$$(arm-none-eabi-nm target/hook-$(HOOK_FEATURE)/$(TARGET)/release/audiohook | awk '/ adi_hook$$/{print $$1}') -o out/flash_audiohook_$(HOOK_FEATURE).bin

# EXPERIMENTAL LVGL UI (crates/shell). Separate outputs: the regular firmware images are not touched.
.PHONY: fw-lvgl flash-lvgl flash-lvgl-emu emu-lvgl lvgl-preview
fw-lvgl: devices/e281/src/pinmap.rs
	mkdir -p out
	$(CARGO) build -p dev-e281 --bin e281 --features lvgl --release --target $(TARGET) $(BUILD_STD) --target-dir target/lvgl
	arm-none-eabi-objcopy -O binary target/lvgl/$(TARGET)/release/e281 out/e281_lvgl.bin
	arm-none-eabi-size target/lvgl/$(TARGET)/release/e281

flash-lvgl: fw-lvgl
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281_lvgl.bin --at 0x100000 -o out/flash_e281_lvgl.bin

flash-lvgl-emu: devices/e281/src/pinmap.rs
	mkdir -p out
	$(CARGO) build -p dev-e281 --bin e281 --features lvgl,emu-end --release --target $(TARGET) $(BUILD_STD) --target-dir target/lvgl-emu
	arm-none-eabi-objcopy -O binary target/lvgl-emu/$(TARGET)/release/e281 out/e281_lvgl_emu.bin
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281_lvgl_emu.bin --at 0x100000 -o out/flash_e281_lvgl_emu.bin

emu-lvgl: flash-lvgl-emu sdimg
	SDCARD=out/sd.img QUIET=1 GUI=1 $(EMU) out/flash_e281_lvgl_emu.bin 100000000000

lvgl-preview:
	mkdir -p out/lvgl-preview
	$(CARGO) run -q -p sc-shell --example preview -- out/lvgl-preview
