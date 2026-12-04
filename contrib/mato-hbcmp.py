#!/usr/bin/env python3
"""Compare grout's glyphs and kerning with HarfBuzz's, word by word.

HarfBuzz reads the font's OpenType tables the way the font's designer
meant them (ligatures, contextual forms, every kerning lookup); grout
uses the groff font description `matofont install` wrote: a list of
kerning pairs and the ligatures fi and fl. Typeset the words of a
corpus with both and the differences show what the description misses.
The idea is Behdad Esfahbod's: shape a corpus with two implementations
and start with the most frequent differences.

    contrib/mato-hbcmp.py [options] ~/src/writing/diary/*.md

Words are runs of letters (and of digits) that occur --min times or more,
weighted by how often they occur. Every word goes through matogrout as
its own paragraph and through hb-shape (package harfbuzz-utils) with the
original font file named in the description's header, with the same
features mato asks for (`--features`, default onum: old style figures).

Options:
    --font NAME      groff font (default AlegreyaR)
    --min N          words seen at least N times (default 2)
    --top N          lines per section of the report (default 25)
    --tolerance U    kerning differences up to U font units count as equal (default 2)
    --features F     hb-shape features (default onum)
    --matogrout P    the matogrout binary (default: target/release next to this script, else $PATH)
    --words FILE     one word per line instead of counting Markdown files
    --tsv FILE       every difference, one per line, for further digging

Sections of the report:
    glyphs   words whose glyphs differ (ligature, contextual or other
             form), grouped by what HarfBuzz did differently
    kerning  pairs whose kerning differs, with grout's and HarfBuzz's
             value in font units
"""
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unicodedata
from pathlib import Path

WORD = re.compile(r"[^\W\d_]+(?:-[^\W\d_]+)*|\d+")


def die(msg):
    sys.exit(f"mato-hbcmp: {msg}")


def args(argv):
    o = {"font": "AlegreyaR", "min": 2, "top": 25, "tolerance": 2, "features": "onum",
         "matogrout": None, "words": None, "tsv": None, "files": []}
    it = iter(argv)
    for a in it:
        if a in ("-h", "--help"):
            print(__doc__)
            sys.exit(0)
        if a.startswith("--"):
            k = a[2:]
            if k not in o or k == "files":
                die(f"unknown option {a}")
            v = next(it, None)
            if v is None:
                die(f"{a} needs a value")
            o[k] = int(v) if isinstance(o[k], int) else v
        else:
            o["files"].append(a)
    if not o["files"] and not o["words"]:
        die("give Markdown files or --words FILE (see --help)")
    return o


def data_dirs():
    dirs = [d for d in os.environ.get("MATO_DATA_DIR", "").split(":") if d]
    xdg = os.environ.get("XDG_DATA_HOME")
    dirs.append(os.path.join(xdg, "mato") if xdg else os.path.expanduser("~/.local/share/mato"))
    dirs += ["/usr/local/share/mato", "/usr/share/mato"]
    return [Path(d) for d in dirs if os.path.isdir(d)]


class Desc:
    """a groff font description: glyph widths, PostScript names, text, kerns"""

    def __init__(self, path):
        self.width, self.ps, self.text, self.kern = {}, {}, {}, {}
        self.fontfile = None
        sec, last = None, None
        kern_lines = []
        for line in path.read_text(encoding="latin-1").splitlines():
            if line.startswith("#"):
                m = re.match(r"#\s+font file:\s*(\S+)", line)
                if m:
                    self.fontfile = m.group(1)
                continue
            if line in ("charset", "kernpairs"):
                sec = line
                continue
            if sec == "kernpairs":
                kern_lines.append(line)
            elif sec == "charset":
                f = line.split("\t")
                if len(f) >= 2 and f[1] == '"':
                    if last:
                        self.alias(f[0], last)
                    continue
                if len(f) < 5:
                    continue
                name, ps = f[0], f[4]
                w = int(f[1].split(",")[0])
                uni = re.search(r"--\s+([0-9A-F]{4,6})", line)
                if name == "---":
                    name = ps
                self.width[name], self.ps[name] = w, ps
                if uni:
                    self.text[name] = chr(int(uni.group(1), 16))
                elif len(name) == 1:
                    self.text[name] = name
                last = name
        for l in kern_lines:
            f = l.split()
            if len(f) == 3:
                self.kern[(self.ps.get(f[0], f[0]), self.ps.get(f[1], f[1]))] = int(f[2])

    def alias(self, name, of):
        self.width[name], self.ps[name] = self.width[of], self.ps[of]
        if of in self.text:
            self.text[name] = self.text[of]


def find_desc(font):
    for d in data_dirs():
        p = d / "devpdf" / font
        if p.is_file():
            return p
    die(f"no font description {font} in mato's data directories")


def matogrout_bin(given):
    if given:
        return given
    # the source tree's build first: the one being worked on
    p = Path(__file__).resolve().parent.parent / "target" / "release" / "matogrout"
    if p.is_file():
        return str(p)
    p = shutil.which("matogrout")
    if p:
        return p
    die("matogrout not found (build it or pass --matogrout)")


def count_words(o):
    c = collections.Counter()
    if o["words"]:
        for w in Path(o["words"]).read_text(encoding="utf-8").split():
            if not w.startswith("#"):
                c[w] += o["min"]
    for f in o["files"]:
        text = Path(f).read_text(encoding="utf-8", errors="replace")
        text = re.sub(r"```.*?```|`[^`]*`|https?://\S+|<[^>]*>", " ", text, flags=re.S)
        c.update(WORD.findall(text))
    return [(w, n) for w, n in c.most_common() if n >= o["min"] and len(w) >= 2]


def grout_lines(groutbin, words, font):
    """typeset every word as a paragraph; per output line the glyphs as
    (groff name, x in machine units, size)"""
    with tempfile.TemporaryDirectory() as td:
        md = Path(td) / "words.md"
        # a heading first, so no word is the first paragraph (no drop cap)
        md.write_text("# x\n\n" + "\n\n".join(words) + "\n", encoding="utf-8")
        r = subprocess.run([groutbin, str(md)], capture_output=True, text=True, encoding="latin-1")
        if r.returncode != 0:
            die(f"matogrout failed: {r.stderr.strip()[:400]}")
    fonts, cur_font, size, x = {}, None, 10000, 0
    lines, cur = [], []
    desc_cache = {}

    def width(name):
        d = desc_cache.get(cur_font)
        return d.width.get(name, 0) if d else 0

    for l in r.stdout.splitlines():
        if not l:
            continue
        c = l[0]
        if l.startswith("x font "):
            _, _, n, name = l.split(None, 3)
            fonts[n] = name
        elif c == "f":
            cur_font = fonts.get(l[1:])
            if cur_font and cur_font not in desc_cache:
                p = None
                for d in data_dirs():
                    if (d / "devpdf" / cur_font).is_file():
                        p = d / "devpdf" / cur_font
                        break
                desc_cache[cur_font] = Desc(p) if p else None
        elif c == "s":
            size = int(l[1:])
        elif c == "H":
            x = int(l[1:])
        elif c == "h":
            x += int(l[1:])
        elif c == "w":
            # wh<n>: a word space
            if l[1:2] == "h":
                x += int(l[2:])
        elif c in "tu":
            for ch in l[1:]:
                cur.append((ch, x, size, cur_font))
                x += width(ch) * size // 1000
        elif c == "C":
            name = l[1:]
            cur.append((name, x, size, cur_font))
            x += width(name) * size // 1000
        elif c == "N":
            pass
        elif c == "n":
            if cur:
                lines.append(cur)
            cur = []
    if cur:
        lines.append(cur)
    return lines, desc_cache


def hb_shape(fontfile, words, features):
    with tempfile.NamedTemporaryFile("w", suffix=".txt", encoding="utf-8", delete=False) as t:
        t.write("\n".join(words) + "\n")
        tf = t.name
    try:
        r = subprocess.run(["hb-shape", f"--features={features}", "--output-format=json", "--no-clusters",
                            fontfile, f"--text-file={tf}"], capture_output=True, text=True)
    finally:
        os.unlink(tf)
    if r.returncode != 0:
        die(f"hb-shape failed: {r.stderr.strip()[:400]}")
    out = [json.loads(l) for l in r.stdout.splitlines() if l.strip()]
    if len(out) != len(words):
        die(f"hb-shape gave {len(out)} lines for {len(words)} words")
    return out


def main(argv):
    o = args(argv)
    if not shutil.which("hb-shape"):
        die("hb-shape missing (Arch: pacman -S harfbuzz-utils)")
    desc = Desc(find_desc(o["font"]))
    if not desc.fontfile or not os.path.isfile(desc.fontfile):
        die(f"the font file of {o['font']} ({desc.fontfile}) is not there")
    words = count_words(o)
    if not words:
        die("no words")
    plain = [w for w, _ in words]
    glines, descs = grout_lines(matogrout_bin(o["matogrout"]), plain, o["font"])

    # match output lines to words by their text; a word broken over two
    # lines (hyphenated) or set in another font is skipped
    digits = {"zero": "0", "one": "1", "two": "2", "three": "3", "four": "4", "five": "5", "six": "6", "seven": "7", "eight": "8", "nine": "9"}

    def norm(line):
        out = []
        for n, x, s, f in line:
            d = descs.get(f) or desc
            t = d.text.get(n)
            if t is None:
                base = n.split(".")[0]
                t = digits.get(base) or (base if len(base) == 1 else None)
            if t is None and "_" in base:
                # a font's own ligature: T_h.liga, u0066_006A
                parts = base.split("_")
                if parts[0].startswith("u") and len(parts[0]) >= 5:
                    parts[0] = parts[0][1:]
                t = "".join(chr(int(p, 16)) if re.fullmatch(r"[0-9A-F]{4,6}", p) else d.text.get(p, "?") for p in parts)
            if t is None:
                t = "?"
            out.append(t)
        # ligatures (U+FB01 fi) back to their letters
        return unicodedata.normalize("NFKC", "".join(out))

    texts = [norm(l) for l in glines]
    by_word = {}
    gi = 0
    for w in plain:
        # the word's line is the next one, after a heading or page number
        # at most; not found nearby: hyphenated, skip the word
        for k in range(gi, min(gi + 4, len(glines))):
            if texts[k] == w:
                if all(f == o["font"] for _, _, _, f in glines[k]):
                    by_word[w] = glines[k]
                gi = k + 1
                break
    shaped = hb_shape(desc.fontfile, [w for w in plain if w in by_word], o["features"])

    glyph_diffs = collections.defaultdict(lambda: [0, []])
    kern_diffs = collections.defaultdict(lambda: [0, None, None, []])
    total = sum(n for w, n in words if w in by_word)
    words_glyph, words_kern = 0, 0
    tsv = []
    hb_iter = iter(shaped)
    for w, n in words:
        if w not in by_word:
            continue
        hb = next(hb_iter)
        g = by_word[w]
        size = g[0][2]
        gnames = [desc.ps.get(name, name) for name, _, _, _ in g]
        hnames = [h["g"] for h in hb]
        if gnames != hnames:
            words_glyph += n
            key = describe(gnames, hnames)
            e = glyph_diffs[key]
            e[0] += n
            if len(e[1]) < 4:
                e[1].append(w)
            tsv.append(("glyphs", w, n, key, " ".join(gnames), " ".join(hnames)))
            continue
        # same glyphs: compare each pair's advance beyond the plain widths
        bad = False
        for i in range(len(g) - 1):
            a, b = gnames[i], gnames[i + 1]
            gk = round((g[i + 1][1] - g[i][1]) * 1000 / size) - desc.width.get(g[i][0], 0)
            hk = hb[i]["ax"] + hb[i + 1]["dx"] - hb[i]["dx"] - desc.width.get(g[i][0], 0)
            if abs(gk - hk) > o["tolerance"]:
                e = kern_diffs[(a, b)]
                e[0] += n
                e[1], e[2] = gk, hk
                if len(e[3]) < 4:
                    e[3].append(w)
                bad = True
                tsv.append(("kern", w, n, f"{a} {b}", str(gk), str(hk)))
        if bad:
            words_kern += n

    print(f"font {o['font']} ({desc.fontfile}), hb-shape features {o['features']}")
    print(f"{len(by_word)} of {len(words)} words compared ({total} occurrences); "
          f"{len(words) - len(by_word)} skipped (hyphenated, other font)")
    pct = lambda k: f"{100 * k / total:.1f} %" if total else "-"
    print(f"glyphs differ in {pct(words_glyph)} of the running words, kerning in {pct(words_kern)}\n")
    print("== glyphs: what HarfBuzz does differently (weighted by frequency)")
    for key, (n, ex) in sorted(glyph_diffs.items(), key=lambda x: -x[1][0])[: o["top"]]:
        print(f"{n:7}  {key:44}  {', '.join(ex)}")
    print("\n== kerning: pairs (grout -> HarfBuzz, font units)")
    for (a, b), (n, gk, hk, ex) in sorted(kern_diffs.items(), key=lambda x: -x[1][0])[: o["top"]]:
        print(f"{n:7}  {a + ' ' + b:28} {gk:5} -> {hk:5}  {', '.join(ex)}")
    if o["tsv"]:
        with open(o["tsv"], "w", encoding="utf-8") as f:
            for row in tsv:
                f.write("\t".join(map(str, row)) + "\n")


def describe(g, h):
    """a short label for how two glyph sequences differ: the first
    differing stretch, e.g. "f l -> f.l l" or "one.tosf -> one" """
    i = 0
    while i < min(len(g), len(h)) and g[i] == h[i]:
        i += 1
    j, k = len(g), len(h)
    while j > i and k > i and g[j - 1] == h[k - 1]:
        j, k = j - 1, k - 1
    a, b = g[i:j], h[i:k]
    # figures: one label for the whole family
    a = [re.sub(r"^(zero|one|two|three|four|five|six|seven|eight|nine)\b", "<fig>", x) for x in a]
    b = [re.sub(r"^(zero|one|two|three|four|five|six|seven|eight|nine)\b", "<fig>", x) for x in b]
    if a and b and all(x == a[0] for x in a) and all(x == b[0] for x in b):
        a, b = a[:1], b[:1]
    return f"{' '.join(a) or '∅'} -> {' '.join(b) or '∅'}"


if __name__ == "__main__":
    main(sys.argv[1:])
