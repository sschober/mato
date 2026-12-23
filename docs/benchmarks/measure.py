#!/usr/bin/env python3
"""How evenly a PDF of the benchmark is set, the same way for every program:

    measure.py FILE.pdf...

Reads the place of every word with pdftotext -bbox, puts lines together and
compares the spaces in a justified line with the font's own (198/1000 em in
Alegreya). Prints JSON.
"""
import html
import json
import re
import statistics
import subprocess
import sys

SIZE, LEFT, WIDTH = 11, 57, 306
SPACE = 0.198 * SIZE
# the badness score: what a hyphen at a line's end adds (LaTeX's own
# \hyphenpenalty), and every other fault (a line stretched to its limit)
HYPHEN, FAULT = 50, 100


def badness(r):
    """TeX's badness of a line whose spaces are r times the font's: 100 when
    they have grown by a half or shrunk by a third, which TeX's fonts allow"""
    return min(100 * abs((r - 1) * (2 if r > 1 else 3)) ** 3, 10000)


def lines(pdf):
    """the lines of the text at its size: page, y, words (x0, x1, text)"""
    out = subprocess.run(["pdftotext", "-bbox", pdf, "-"], capture_output=True, text=True, check=True).stdout
    found = []
    for number, page in enumerate(out.split("<page ")[1:], 1):
        rows = {}
        for x0, y0, x1, y1, word in re.findall(r'xMin="([\d.-]+)" yMin="([\d.-]+)" xMax="([\d.-]+)" yMax="([\d.-]+)">([^<]*)<', page):
            x0, y0, x1, y1 = map(float, (x0, y0, x1, y1))
            # an italic word's box can begin a little higher or lower
            y = next((k for k in rows if abs(k - y0) < 4), y0)
            rows.setdefault(y, []).append((x0, x1, y1 - y0, html.unescape(word)))
        for y in sorted(rows):
            words = sorted(rows[y])
            found.append((number, y, [(a, b, w) for a, b, _, w in words], max(h for _, _, h, _ in words)))
    height = statistics.mode(round(h, 1) for *_, h in found)
    # (not the headings, the footnote, the page numbers)
    return [(p, y, w) for p, y, w, h in found if abs(h - height) < .6 and not (len(w) == 1 and re.fullmatch(r"-?\d+-?", w[0][2]))]


def measure(pdf):
    ls = lines(pdf)
    ratios, hyphens, run, runs, worst, lasts, short, over, alone = [], 0, 0, 0, [], 0, 0, 0, 0
    for i, (page, y, words) in enumerate(ls):
        right = words[-1][1]
        end = i + 1 == len(ls) or ls[i + 1][2][0][0] > LEFT + 8 or len(words) > 1 and right < LEFT + WIDTH - 6
        hyphen = words[-1][2][-1] in "-\u00ad\u2010"
        run = run + 1 if hyphen else 0
        hyphens += hyphen
        runs += run == 3
        if right > LEFT + WIDTH + 4:
            over += 1
        if end:
            lasts += 1
            short += len(words) == 1 and right < LEFT + WIDTH / 6 and i > 0 and words[0][0] < LEFT + 8
            continue
        # a single word that does not fill its line
        alone += len(words) == 1 and right < LEFT + WIDTH - 6
        gaps = [b[0] - a[1] for a, b in zip(words, words[1:])]
        if gaps:
            r = statistics.mean(gaps) / SPACE
            ratios.append(r)
            worst.append((round(r, 2), page, " ".join(w for *_, w in words)))
    n = len(ratios)
    share = lambda k: round(100 * k / n, 1)
    spaces = sum(map(badness, ratios))
    faults = FAULT * (runs + short + over + alone)
    return {
        "pages": ls[-1][0], "lines": len(ls), "justified": n,
        "mean": round(statistics.mean(ratios), 2), "spread": round(statistics.pstdev(ratios), 2),
        "over150": share(sum(r > 1.5 for r in ratios)), "over200": share(sum(r > 2 for r in ratios)),
        "under75": share(sum(r < .75 for r in ratios)),
        "hyphens": share(hyphens), "hyphen_runs": runs, "short_last": short, "sticking_out": over, "alone": alone,
        # per line: from the spaces, the hyphens, the other faults, and all
        "badness": [round(x / len(ls), 1) for x in (spaces, HYPHEN * hyphens, faults, spaces + HYPHEN * hyphens + faults)],
        "widest": sorted(worst)[-3:], "narrowest": sorted(worst)[:2],
    }


if __name__ == "__main__":
    print(json.dumps({f: measure(f) for f in sys.argv[1:]}, indent=1, ensure_ascii=False))
