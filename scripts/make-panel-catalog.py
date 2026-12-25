"""Builds shared/data/panel-catalog.tsv, the names and search readings of the symbol and emoji panel.

Inputs: Unicode's emoji-test.txt and CLDR annotations (downloaded into --source), the readings in the pinned upstream
lexicon, the symbol pages in shared/src/symbols.rs and the hand-written shared/data/panel-words.tsv.

Each output line is `text<TAB>page<TAB>name<TAB>first readings<TAB>other readings<TAB>English`. Page 0-8 is an emoji
group and `s` a symbol. Readings are separated by `/`, their syllables by a space.
"""

import argparse
import json
import math
import re
import unicodedata
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CLDR = "48.0.0"
EMOJI = "16.0"
BASE = f"https://raw.githubusercontent.com/unicode-org/cldr-json/{CLDR}/cldr-json"
SOURCES = {
    "a-zh-Hant.json": f"{BASE}/cldr-annotations-full/annotations/zh-Hant/annotations.json",
    "a-en.json": f"{BASE}/cldr-annotations-full/annotations/en/annotations.json",
    "d-zh-Hant.json": f"{BASE}/cldr-annotations-derived-full/annotationsDerived/zh-Hant/annotations.json",
    "d-en.json": f"{BASE}/cldr-annotations-derived-full/annotationsDerived/en/annotations.json",
    "emoji-test.txt": f"https://unicode.org/Public/emoji/{EMOJI}/emoji-test.txt",
}
GROUPS = [
    "Smileys & Emotion", "People & Body", "Animals & Nature", "Food & Drink", "Travel & Places",
    "Activities", "Objects", "Symbols", "Flags",
]
SKIN = re.compile("[\U0001F3FB-\U0001F3FF]")
ZHUYIN = re.compile("[ㄅ-ㄩ]+[ˊˇˋ˙]?")
# A reading this much rarer (log10) than the word's most common one is left out.
RARE = 1.5
TAIWAN = "\U0001F1F9\U0001F1FC"


def fetch(source):
    source.mkdir(parents=True, exist_ok=True)
    for name, url in SOURCES.items():
        if not (source / name).exists():
            with urllib.request.urlopen(url, timeout=60) as reply:
                (source / name).write_bytes(reply.read())


def bare(text):
    return text.replace("\ufe0f", "")


class Names:
    """CLDR's name and keywords for a character in one language."""

    def __init__(self, source, language):
        self.entries = {}
        for prefix, root in (("d", "annotationsDerived"), ("a", "annotations")):
            data = json.loads((source / f"{prefix}-{language}.json").read_text(encoding="utf-8"))
            self.entries.update({bare(k): v for k, v in data[root]["annotations"].items()})

    def of(self, text):
        entry = self.entries.get(bare(text), {})
        name = (entry.get("tts") or [""])[0]
        if name.startswith("旗子：") or name.startswith("flag: "):
            name = re.split("[：:]", name, maxsplit=1)[1].strip()
        return name, entry.get("default", [])


class Readings:
    """Zhuyin readings from the lexicon, joined from the longest known pieces when a word is not in it."""

    def __init__(self, lexicon):
        self.words = {}
        for line in lexicon.read_text(encoding="utf-8").splitlines():
            parts = line.split(" ")
            if len(parts) != 3:
                continue
            syllables = parts[0].split("-")
            if len(syllables) == len(parts[1]) and all(ZHUYIN.fullmatch(s) for s in syllables):
                self.words.setdefault(parts[1], {})[" ".join(syllables)] = float(parts[2])

    def known(self, word):
        found = self.words.get(word, {})
        best = max(found.values(), default=-math.inf)
        return sorted((r for r in found if found[r] >= best - RARE), key=lambda r: -found[r])

    def of(self, word):
        word = re.sub("[^\u4e00-\u9fff]", "", word)
        if not word or self.known(word):
            return self.known(word)
        pieces, at = [], 0
        while at < len(word):
            for end in range(len(word), at, -1):
                if known := self.known(word[at:end]):
                    pieces.append(known[0])
                    at = end
                    break
            else:
                return []
        return [" ".join(pieces)]


def curated(path):
    words = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            texts, said = line.split("\t")
            for text in texts.split(" "):
                words.setdefault(bare(text), []).extend(said.split(" "))
    return words


def emoji(path):
    group = ""
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("# group:"):
            group = line.split(":")[1].strip()
        found = re.match(r"([0-9A-F ]+?)\s*; fully-qualified", line)
        text = "".join(chr(int(c, 16)) for c in found[1].split()) if found else ""
        if text and not SKIN.search(text):
            yield text, str(GROUPS.index(group))


def symbols(path):
    source = path.read_text(encoding="utf-8")
    for name, page in re.findall(r'name: "([^"]+)",\s*symbols: "([^"]+)"', source):
        for text in page:
            yield text, name


def about(text, page):
    """Keywords every symbol gets: its page and, for a numbered one, its number."""
    words = page.split("與")
    number = unicodedata.numeric(text, 0)
    if page == "編號" and 1 <= number <= 20:
        tens, ones = divmod(int(number), 10)
        digits = "零一二三四五六七八九"
        words.append(f"{digits[tens] if tens > 1 else ''}{'十' if tens else ''}{digits[ones] if ones else ''}")
        words.append("數字")
    return words


def unique(items):
    return list(dict.fromkeys(i for i in items if i))


class Catalog:
    def __init__(self, source):
        self.zh, self.en = Names(source, "zh-Hant"), Names(source, "en")
        self.readings = Readings(ROOT / "upstream/shanjie/data/lexicon/mcbpmf-data.txt")
        self.said = curated(ROOT / "shared/data/panel-words.tsv")
        self.unread = set()

    def read(self, words):
        found = []
        for word in words:
            readings = self.readings.of(word)
            if not readings and re.search("[\u4e00-\u9fff]", word):
                self.unread.add(word)
            found += readings
        return unique(found)

    def row(self, text, page, extra=()):
        name, keywords = self.zh.of(text)
        english, english_words = self.en.of(text)
        said = self.said.get(bare(text), [])
        if page == "s" and not english:
            english = unicodedata.name(text, "").lower()
        first = self.read([name, *said])
        others = [r for r in self.read([*keywords, *extra]) if r not in first]
        words = unique(re.sub(r"[^a-z0-9 ]", "", w.lower()).strip() for w in [english, *english_words])
        fields = [text, page, name or (said or list(extra))[0], "/".join(first), "/".join(others), "/".join(words)]
        return "\t".join(fields)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT / "build/panel-source")
    source = parser.parse_args().source
    fetch(source)
    catalog = Catalog(source)
    # The page of flags starts with Taiwan's.
    listed = sorted(emoji(source / "emoji-test.txt"), key=lambda e: (e[1], e[1] == "8" and e[0] != TAIWAN))
    rows = [catalog.row(text, page) for text, page in listed]
    rows += [catalog.row(text, "s", about(text, name)) for text, name in symbols(ROOT / "shared/src/symbols.rs")]
    listed = {bare(row.split("\t")[0]) for row in rows}
    if stray := sorted(set(catalog.said) - listed):
        raise SystemExit(f"panel-words.tsv names characters the panel does not have: {' '.join(stray)}")
    header = f"# Generated by scripts/make-panel-catalog.py from Emoji {EMOJI} and CLDR {CLDR}; do not edit.\n"
    (ROOT / "shared/data/panel-catalog.tsv").write_text(header + "\n".join(rows) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} entries; no reading for {len(catalog.unread)} words: {' '.join(sorted(catalog.unread)[:40])}")


if __name__ == "__main__":
    main()
