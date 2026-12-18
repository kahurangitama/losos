#!/usr/bin/env python3
"""Audio sweep: make the ideal signal, or analyse a recording of the phone playing it.

  audio_sweep.py gen out.wav          the ideal sweep (what Settings > Audio test > Sweep sends), 16 kHz mono
  audio_sweep.py analyze rec.wav      cut a recording into steps by the marker beeps and measure each

Record the phone's output (best: a 3.5 mm cable from the headset jack into the computer's line or microphone input, so
no speaker or room is in the way; otherwise a microphone close to the headset) while the phone runs the sweep. The
recording may be any format macOS `afconvert` reads (wav, mov, m4a...). STEPS and the timings must match
crates/shell/src/sweep.rs. Pure Python, no packages.
"""
import math, os, struct, subprocess, sys, tempfile, wave

RATE = 16000
CHUNK = 256
PHASES = [4608, 3328, 3072, 48128]   # silence, marker, silence, signal
MARKER_HZ = 1500
# (level, analog gain L/R, digital, dac mode)
STEPS = [(1, 4, 0, 0), (2, 4, 0, 0), (4, 4, 0, 0), (6, 4, 0, 0), (7, 4, 0, 0), (8, 4, 0, 0)] \
    + [(6, g, 0, 0) for g in (0, 1, 2, 4, 6, 8, 10, 11, 12, 13, 14, 15)] \
    + [(6, 12, d, 0) for d in (0, 1, 2, 3)] + [(6, 12, 0, 1), (6, 12, 0, 2), (6, 12, 0, 0)]


def sine(f, t):
    return 16384.0 * math.sin(2 * math.pi * f * t / RATE)


def ideal():
    out = []
    for level, *_ in STEPS:
        out += [0] * PHASES[0]
        out += [int(sine(MARKER_HZ, t) / 2) for t in range(PHASES[1])]
        out += [0] * PHASES[2]
        out += [max(-32768, min(32767, int((sine(55, t) * 6 + sine(440, t) * 3) / 10 * level / 5))) for t in range(PHASES[3])]
    return out


def write_wav(path, x):
    w = wave.open(path, "wb")
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(struct.pack("<%dh" % len(x), *x))
    w.close()


def load(path):
    src = path
    tmp = None
    try:
        w = wave.open(path)
        ok = w.getframerate() == RATE and w.getnchannels() == 1 and w.getsampwidth() == 2
        w.close()
    except Exception:
        ok = False
    if not ok:
        tmp = os.path.join(tempfile.mkdtemp(), "rec16k.wav")
        subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@%d" % RATE, "-c", "1", path, tmp], check=True)
        src = tmp
    w = wave.open(src)
    n = w.getnframes()
    return list(struct.unpack("<%dh" % n, w.readframes(n)))


def tone(x, f):
    """Amplitude (peak) of frequency f in x, Goertzel-style."""
    c = s = 0.0
    k = 2 * math.pi * f / RATE
    for i, v in enumerate(x):
        c += v * math.cos(k * i)
        s += v * math.sin(k * i)
    return 2 * math.hypot(c, s) / len(x)


def markers(x):
    win = RATE // 100
    mags = [tone(x[i:i + win], MARKER_HZ) for i in range(0, len(x) - win, win)]
    top = max(mags) or 1
    on = [m > 0.3 * top for m in mags]
    runs, i = [], 0
    while i < len(on):
        if on[i]:
            j = i
            while j < len(on) and on[j]:
                j += 1
            if j - i >= 15:  # at least 150 ms
                runs.append(i * win)
            i = j
        else:
            i += 1
    return runs


def db(v):
    return 20 * math.log10(v) if v > 0 else -999.0


def analyze(x, label=""):
    starts = markers(x)
    if len(starts) != len(STEPS):
        print("warning: found %d marker beeps, expected %d; steps may be mislabelled" % (len(starts), len(STEPS)), file=sys.stderr)
    skip, length = 8000, 32000
    rows = []
    for n, m in enumerate(starts[: len(STEPS)]):
        a = m + PHASES[1] + PHASES[2] + skip
        seg = x[a:a + length]
        if len(seg) < length:
            break
        mean = sum(seg) / len(seg)
        seg = [v - mean for v in seg]
        amp = {f: tone(seg, f) for f in (55, 110, 165, 220, 440, 880)}
        rms2 = sum(v * v for v in seg) / len(seg)
        known = sum(a_ * a_ / 2 for a_ in amp.values())
        peak = max(abs(v) for v in seg)
        flat = sum(1 for v in seg if abs(v) >= 0.97 * peak) / len(seg)
        rows.append((n, STEPS[n], amp, math.sqrt(max(rms2 - known, 0) / rms2) if rms2 else 0, flat, peak))
    ref = next((r[2][55] for r in rows if r[1] == (6, 4, 0, 0)), None)
    print(label)
    print("step  level gain dig dac | 55Hz rel dB | bass THD % | tone THD % | 440-55 dB (ideal -6.0) | other % | flat %")
    for n, (lv, g, d, dac), amp, other, flat, peak in rows:
        thd_b = 100 * math.sqrt(amp[110] ** 2 + amp[165] ** 2 + amp[220] ** 2) / amp[55] if amp[55] else 0
        thd_t = 100 * amp[880] / amp[440] if amp[440] else 0
        rel = db(amp[55] / ref) if ref else db(amp[55])
        note = "  <- distorted" if thd_b > 8 or flat > 0.08 else ""
        print("%3d   %3d  %3d  %2d  %2d | %+8.1f    | %8.1f   | %8.1f   | %+8.1f               | %6.1f  | %5.1f%s"
              % (n + 1, lv, g, d, dac, rel, thd_b, thd_t, db(amp[440] / amp[55]) if amp[55] else 0, 100 * other, 100 * flat, note))


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "gen":
        write_wav(sys.argv[2], ideal())
        print("wrote", sys.argv[2], "(%.0f s)" % (len(STEPS) * sum(PHASES) / RATE))
    elif len(sys.argv) == 3 and sys.argv[1] == "analyze":
        analyze(load(sys.argv[2]), sys.argv[2])
    else:
        print(__doc__)
        sys.exit(1)


main()
