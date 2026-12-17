#!/usr/bin/env python3
"""Boot the built firmware in the sc6531efm emulator and check what ends up on the LCD.

usage: python3 -I tools/emu_test.py <emulator> <flash.bin> <sd.img> <outdir>
Scenarios use the emulator's KEYS=idx:press_us:hold_us script (matrix idx: 8=OK, 15=Down,
7=Up, 30=End, 16/19 = digits '2'/'0').
"""
import os
import subprocess
import sys

emu, flash, sd, out = sys.argv[1:5]
W, H = 240, 320
AMBER = (255, 176, 0)
MENU_BG = (16, 24, 48)
BLACK = (0, 0, 0)
GREEN_BG = (0, 24, 0)
BG_CAL = (16, 24, 48)


def run(name, keys, stop_us):
    shot = os.path.join(out, name + ".ppm")
    env = dict(os.environ, SDCARD=sd, QUIET="1", STOP_US=str(stop_us), SHOT=shot)
    if keys:
        env["KEYS"] = keys  # an empty KEYS makes the emulator's parser panic
    r = subprocess.run([emu, flash, "100000000000"], env=env, capture_output=True, text=True, timeout=600)
    if "[abort" in r.stderr or "[undef" in r.stderr:
        sys.exit(f"{name}: CPU fault during run\n{r.stderr[-500:]}")
    d = open(shot, "rb").read()
    px = d[len(d) - W * H * 3:]

    def at(x, y):
        o = (y * W + x) * 3
        # PPM was expanded from RGB565; compare with 5/6-bit tolerance
        return tuple(px[o:o + 3])

    return at


def near(c, want, tol=8):
    return all(abs(a - b) <= tol for a, b in zip(c, want))


def count(at, want, x0=0, y0=0, x1=W, y1=H):
    return sum(near(at(x, y), want) for y in range(y0, y1) for x in range(x0, x1))


fails = []


def check(cond, msg):
    print(("ok   " if cond else "FAIL ") + msg)
    if not cond:
        fails.append(msg)


# 1. boot: menu with both apps discovered on the SD card, first one selected
m = run("menu", "", 3_000_000)
check(near(m(5, 20), AMBER), "menu: first app cell is selected (amber frame)")
check(near(m(120, 200), MENU_BG), "menu: flat background drawn below the grid")
check(count(m, (255, 255, 255), 90, 20, 160, 70) > 50, "menu: second app (icon + label) present")
check(count(m, (255, 255, 255), 170, 20, 240, 70) > 50, "menu: third app present")

# 2. Right,Right,OK launches Counter (menu order: Calculator, Calendar, Counter, Files, Gallery, Keys, Music, NES) from SD, three Up presses -> app screen drawn by the app via the System API
a = run("counter", "9:3000000:100000,9:3500000:100000,8:4000000:100000,7:5000000:100000,7:5500000:100000,7:6000000:100000", 7_000_000)
check(near(a(200, 150), BLACK), "counter: app screen (black background) shown")
check(count(a, AMBER, 8, 40, 40, 50) > 10, "counter: orange counter value drawn")

# 3. End leaves the app and redraws the menu
b = run("end", "9:3000000:100000,9:3500000:100000,8:4000000:100000,7:5000000:100000,30:6000000:100000", 8_000_000)
check(not near(b(120, 200), BLACK) and near(b(165, 20), AMBER), "end: back in the menu (Counter still selected)")

# 4. Down + Right + Right + OK (Gallery sorts before Keys) launches the relocated app (pointer table + .bss), keys '4' then '0'
c = run("keys", "15:3500000:100000,9:4000000:100000,9:4500000:100000,8:5000000:100000,2:6000000:100000,19:6500000:100000", 8_000_000)
check(near(c(200, 150), GREEN_BG), "keys: relocated app launched")
check(count(c, AMBER, 88, 32, 100, 42) > 5, "keys: last key name drawn via relocated pointer")
check(count(c, AMBER, 72, 48, 90, 58) > 5, "keys: event counter drawn (.bss zeroed and updated)")

# 5. Calendar: opens on December 2026 (15th selected); Down = +7 days -> 22nd; soft-right -> January 2027
CAL_AMBER_BG = AMBER
cal = run("calendar", "9:3500000:100000,8:4000000:100000", 6_000_000)
check(near(cal(200, 250), BG_CAL) and count(cal, AMBER, 0, 40, 240, 290) > 100, "calendar: grid drawn with selected day highlighted")
cal2 = run("calendar2", "9:3500000:100000,8:4000000:100000,15:5000000:100000,10:6000000:100000", 8_000_000)
# the highlighted day moved: compare amber pixel positions between the two shots
def amber_cells(at):
    return {(x // 32, y // 30) for y in range(56, 260) for x in range(8, 232) if near(at(x, y), AMBER)}
check(amber_cells(cal) != amber_cells(cal2) and len(amber_cells(cal2)) >= 1, "calendar: cursor moved after Down + next month")

# 6. Calculator (first app): 7 x 6 = on the real keypad indices -> 42 right-aligned in the LCD box
LCD_FG = (10, 20, 10)
LCD_BG = (170, 200, 150)
k = run("calc", "8:4000000:100000,3:5000000:100000,5:5500000:100000,12:6000000:100000,8:6500000:100000", 8_000_000)
check(near(k(20, 70), LCD_BG, 12), "calculator: LCD box drawn")
check(count(k, LCD_FG, 180, 56, 224, 70, ) > 15, "calculator: result digits drawn right-aligned")
k2 = run("calc2", "8:4000000:100000,3:5000000:100000", 6_000_000)
check(count(k2, LCD_FG, 180, 56, 224, 70) > 5 and count(k2, LCD_FG, 180, 56, 224, 70) < count(k, LCD_FG, 180, 56, 224, 70) + 40, "calculator: typing shows digit")

sys.exit(1 if fails else 0)
