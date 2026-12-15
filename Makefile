# Targets
#   make test            host tests (ABI, FAT, packaging, end-to-end in the host simulator)
#   make sim             host simulator (PNG frames in out/sim)
#   make apps            build all apps for the device -> out/apps/*.app
#   make sdimg           FAT32 SD card image with /apps/*.app -> out/sd.img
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
APPS         = calculator calendar counter keys files
FAST_APPS    = nes
APP_NAME_calculator = Calculator
APP_NAME_calendar = Calendar
APP_NAME_counter = Counter
APP_NAME_keys    = Keys
APP_NAME_nes     = NES
APP_NAME_files   = Files

.PHONY: test sim apps sdimg pinmap fw fw-emu flash-emu flash flash-bringup emu-bringup plan plan-bringup emu emu-shot emu-test
test:
	$(CARGO) test

sim:
	mkdir -p out/sim sdcard/apps
	$(CARGO) run -q -p mkapp -- sim --name Counter --icon apps/counter/icon.txt --index 0 -o sdcard/apps/counter.app
	$(CARGO) run -q -p dev-sim -- --sdcard sdcard --keys "snap,ok,up,up,snap,end,snap" --out out/sim

# Apps are position independent (-pie, relocation-model=pic); mkapp turns the ELF into a .app.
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
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_calculator)" --icon apps/calculator/icon.txt out/apps/calculator.elf -o out/apps/calc.app
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_calendar)" --icon apps/calendar/icon.txt out/apps/calendar.elf -o out/apps/calendar.app
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_counter)" --icon apps/counter/icon.txt out/apps/counter.elf -o out/apps/counter.app
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_keys)" --icon apps/keys/icon.txt out/apps/keys.elf -o out/apps/keys.app
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_files)" --icon apps/files/icon.txt out/apps/files.elf -o out/apps/files.app
	$(CARGO) run -q -p mkapp -- elf --name "$(APP_NAME_nes)" --icon apps/nes/icon.txt out/apps/nes.elf -o out/apps/nes.app

sdimg: apps
	$(CARGO) run -q -p mkapp -- image -o out/sd.img out/apps/calc.app out/apps/calendar.app out/apps/counter.app out/apps/keys.app out/apps/files.app out/apps/nes.app $(foreach r,$(ROMS),--rom $(r))

pinmap: devices/e281/src/pinmap.rs
devices/e281/src/pinmap.rs:
	$(CARGO) run -q -p mkapp -- pinmap --orig $(STOCK_FLASH) -o $@

fw: devices/e281/src/pinmap.rs
	mkdir -p out
	$(CARGO) build -p dev-e281 --release --target $(TARGET) $(BUILD_STD)
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/e281 out/e281.bin
	arm-none-eabi-objcopy -O binary target/$(TARGET)/release/bringup out/bringup.bin
	arm-none-eabi-size target/$(TARGET)/release/e281 target/$(TARGET)/release/bringup

flash: fw
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281.bin --at 0x100000 -o out/flash_e281.bin

fw-emu:
	mkdir -p out
	$(CARGO) build -p dev-e281 --bin e281 --features emu-end --release --target $(TARGET) $(BUILD_STD) --target-dir target/emu
	arm-none-eabi-objcopy -O binary target/emu/$(TARGET)/release/e281 out/e281_emu.bin

# emulator image: same firmware plus the idx-30 -> END alias (the emulator has no power key)
flash-emu: fw-emu
	$(CARGO) run -q -p mkapp -- flash --orig $(STOCK_FLASH) --fw out/e281_emu.bin --at 0x100000 -o out/flash_e281_emu.bin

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

emu-test: flash-emu sdimg
	mkdir -p out/emu
	python3 -I tools/emu_test.py $(EMU) out/flash_e281_emu.bin out/sd.img out/emu

emu-bringup: flash-bringup sdimg
	SDCARD=out/sd.img QUIET=1 STOP_US=$(BRINGUP_STOP_US) SHOT=out/bringup.ppm $(EMU) out/flash_bringup.bin 100000000000
	python3 -I $(HOME)/sc6531efm/tools/ppm2png.py out/bringup.ppm out/bringup.png
