#!/usr/bin/env python3
"""Word lists for the T9 dictionaries: build/words/<code>.txt, one word a line, most frequent first.

    python3 tools/fetch_words.py [uk en ...]

Frequencies: hermitdave/FrequencyWords (OpenSubtitles 2018, CC BY-SA 4.0). Subtitles are full of typos and foreign words,
so a word is kept only if the LibreOffice spelling dictionary of the language knows it. Names of that dictionary which the
subtitles lack are added at the end. The lists are not in git: they are large and have licences of their own.
"""
import pathlib
import re
import sys
import urllib.request

FREQ = "https://raw.githubusercontent.com/hermitdave/FrequencyWords/{sha}/content/2018/{lang}/{lang}_{size}.txt"
FREQ_SHA = "525f9b560de45753a5ea01069454e72e9aa541c6"
DICT = "https://raw.githubusercontent.com/LibreOffice/dictionaries/{sha}/{path}"
DICT_SHA = "79195b017e6d70151337856c59e7d13d311d6630"
# code: size of the frequency list, spelling dictionary, letters of a word
LANGS = {
    "uk": ("full", "uk_UA/uk_UA", "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя'"),
    "en": ("50k", "en/en_US", "abcdefghijklmnopqrstuvwxyz'"),
}
ROOT = pathlib.Path(__file__).resolve().parent.parent / "build" / "words"


def get(url, cache):
    if not cache.exists():
        cache.parent.mkdir(parents=True, exist_ok=True)
        with urllib.request.urlopen(url, timeout=120) as r:
            data = r.read()
        cache.write_bytes(data)
    return cache.read_text(encoding="utf-8")


class Speller:
    """Enough of hunspell to say whether a word is right: stems, one suffix, one prefix, and both together."""

    def __init__(self, aff, dic):
        self.stems = {}
        for line in dic.splitlines()[1:]:
            word, _, flags = line.split("\t")[0].split(" ")[0].partition("/")
            if word and word[0] != "+":
                self.stems.setdefault(word, set()).update(flags or " ")
        self.suffixes, self.prefixes, cross = {}, {}, {}
        for line in aff.splitlines():
            f = line.split()
            if len(f) == 4 and f[0] in ("SFX", "PFX") and f[2] in "YN":
                cross[f[1]] = f[2] == "Y"
            elif len(f) >= 5 and f[0] in ("SFX", "PFX"):
                strip = "" if f[2] == "0" else f[2]
                add = "" if f[3].split("/")[0] == "0" else f[3].split("/")[0]
                end = f[0] == "SFX"
                cond = re.compile(f[4] + "$" if end else f[4])
                (self.suffixes if end else self.prefixes).setdefault(add, []).append((f[1], strip, cond, cross.get(f[1])))

    def unsuffixed(self, w):
        for n in range(len(w)):
            for flag, strip, cond, cross in self.suffixes.get(w[len(w) - n:], ()):
                stem = w[:len(w) - n] + strip
                if cond.search(stem):
                    yield stem, flag, cross

    def unprefixed(self, w):
        for n in range(1, len(w)):
            for flag, strip, cond, cross in self.prefixes.get(w[:n], ()):
                stem = strip + w[n:]
                if cond.match(stem):
                    yield stem, flag, cross

    def exact(self, w):
        if w in self.stems or any(f in self.stems.get(s, ()) for s, f, _ in self.unsuffixed(w)):
            return True
        for s, f, cross in self.unprefixed(w):
            if f in self.stems.get(s, ()):
                return True
            if cross and any(c and {f, g} <= self.stems.get(t, set()) for t, g, c in self.unsuffixed(s)):
                return True
        return False

    def knows(self, w):
        return self.exact(w) or self.exact(w[:1].upper() + w[1:])


def main():
    for code in sys.argv[1:] or LANGS:
        size, path, letters = LANGS[code]
        src = ROOT / "src"
        freq = get(FREQ.format(sha=FREQ_SHA, lang=code, size=size), src / f"{code}_freq.txt")
        base = path.rsplit("/", 1)[1]
        aff, dic = (get(DICT.format(sha=DICT_SHA, path=path + e), src / (base + e)) for e in (".aff", ".dic"))
        spell = Speller(aff, dic)
        ok = re.compile(f"[{letters}]+")
        words = {}
        for line in freq.splitlines():
            w = line.split(" ")[0].lower().replace("’", "'").replace("ʼ", "'")
            if ok.fullmatch(w) and w.strip("'") == w and len(w) <= 24 and w not in words and (len(w) > 1 or w in spell.stems) and spell.knows(w):
                words[w] = None
        common = len(words)
        for w in sorted(spell.stems):
            if len(w) > 1 and w[0].isupper() and w[1:].islower() and ok.fullmatch(w.lower()) and w[-1] != "'" and len(w) <= 24:
                words.setdefault(w.lower())
        (ROOT / f"{code}.txt").write_text("\n".join(words) + "\n", encoding="utf-8")
        print(f"{code}: {common} common words, {len(words) - common} names")


if __name__ == "__main__":
    main()
