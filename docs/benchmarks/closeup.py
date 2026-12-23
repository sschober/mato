#!/usr/bin/env python3
"""One paragraph of the benchmark from close by, as a drawing:

    closeup.py FILE.pdf OUT.svg

The paragraph (START, on page PAGE) with the spaces that are too wide or too
narrow in color and a hairline at the right margin; below it, larger, the word
WORD and the end of two lines. The letters are the PDF's own.
"""
import re
import subprocess
import sys

from measure import LEFT, SPACE, WIDTH, lines

START, PAGE, WORD = ("Filby", "became", "pensive."), 2, "Thickness,"
# spaces, times the font's own: up to where, in what color
NARROW, WIDE, VERY = (.8, "#a9cdf5"), (1.33, "#ffd58a"), (1.75, "#ff9a86")
LEAD, EDGE = 14, LEFT + WIDTH


def color(r):
    return VERY[1] if r > VERY[0] else WIDE[1] if r > WIDE[0] else NARROW[1] if r < NARROW[0] else None


def paragraph(pdf, start, page=None, width=WIDTH):
    """the paragraph that begins with these words, its lines and their
    baselines, and a drawing of it that is not shown yet"""
    found = [(p, y, words) for p, y, words in lines(pdf) if page in (None, p)]
    # (in a narrow column the words are on more than one line)
    text = [re.sub("[-\u00ad\u2010]$", "", "".join(t for *_, t in words)) for *_, words in found]
    first = next(i for i in range(len(found)) if "".join(text[i:i + 6]).startswith("".join(start)))
    page = found[first][0]
    ls = [(y, words) for p, y, words in found[first:] if p == page]
    last = next((i for i in range(1, len(ls)) if ls[i][1][0][0] > LEFT + 8), len(ls))
    para = ls[:last]
    svg = subprocess.run(["pdftocairo", "-svg", "-f", str(page), "-l", str(page), pdf, "-"], capture_output=True, text=True, check=True).stdout
    glyphs = [(g, float(x), float(y)) for g, x, y in re.findall(r'<use xlink:href="#([\w-]+)" x="([\d.]+)" y="([\d.]+)"/>', svg)]
    # each line's baseline: where most of its letters stand
    ys = [y for *_, y in glyphs]
    base = [max(set(near), key=near.count) for near in ([y for y in ys if top + 4 < y < top + 16] for top, _ in para)]
    glyphs = [g for g in glyphs if base[0] - 6 < g[2] < base[-1] + 4]
    used = {g for g, *_ in glyphs}
    shapes = [(i, d) for i, d in re.findall(r'<g id="([\w-]+)">\s*(<path d="[^"]*"/>)\s*</g>', svg) if i in used]
    # (groff's spaces are letters without a shape)
    drawn = {i for i, _ in shapes}
    assert len(drawn) > 20
    out = ["<defs>"]
    out += [f'<g id="{i}">{re.sub(r"[0-9]+[.][0-9]+", lambda m: f"{float(m[0]):.2f}", d)}</g>' for i, d in shapes]
    out.append('<g id="page">')
    for (_, words), y in zip(para, base):
        # (the last line is not justified)
        for a, b in zip(words, words[1:]) if y != base[-1] else ():
            if c := color((b[0] - a[1]) / SPACE):
                out.append(f'<rect x="{a[1]:.2f}" y="{y - 8.5:.2f}" width="{b[0] - a[1]:.2f}" height="11" fill="{c}"/>')
    edge = LEFT + width
    out.append(f'<path d="M{edge} {base[0] - 10:.1f}V{base[-1] + 4:.1f}" stroke="#d2321e" stroke-width=".35"/>')
    out += [f'<use href="#{g}" x="{x:.2f}" y="{y:.2f}"/>' for g, x, y in glyphs if g in drawn]
    out.append("</g></defs>")
    return para, base, out


def drawing(w, h, out):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:g} {h:.0f}" width="{w * 2:g}" height="{h * 2:.0f}"><rect width="100%" height="100%" fill="#fff"/>' + "\n".join(out) + "</svg>\n"


def column(pdf, start, width, room=60):
    """the paragraph alone, with room for what sticks out of the margin"""
    _, base, out = paragraph(pdf, start, None, width)
    x0, w, h = LEFT - 6, width + room, base[-1] - base[0] + 20
    out.append(f'<svg x="0" y="0" width="{w}" height="{h:.1f}" viewBox="{x0} {base[0] - 13:.1f} {w} {h:.1f}"><use href="#page"/></svg>')
    return drawing(w, h, out)


def closeup(pdf):
    para, base, out = paragraph(pdf, START, PAGE)
    x0, w, h = LEFT - 6, WIDTH + 14, base[-1] - base[0] + 17

    def view(x, y, width, height, sx, sy, sw, sh):
        out.append(f'<svg x="{x}" y="{y:.1f}" width="{width}" height="{height}" viewBox="{sx:.1f} {sy:.1f} {sw:.1f} {sh:.1f}" preserveAspectRatio="xMinYMid"><use href="#page"/></svg>')

    view(0, 3, w, f"{h:.1f}", x0, base[0] - 11, w, h)
    # below: the word, and a line that ends in a hyphen with the one above
    word, y = next((w, y) for (_, words), y in zip(para, base) for w in words if w[2] == WORD)
    k = next(i for i, (_, words) in enumerate(para) if words[-1][2][-1] in "-\u00ad\u2010")
    k, top = max(k, 1), h + 12
    out.append(f'<path d="M6 {top - 4:.1f}H{w - 8}" stroke="#bbb" stroke-width=".5"/>')
    wide = word[1] - word[0]
    view(6, top + 10, f"{3 * wide:.1f}", 42, word[0], y - 10, wide, 14)
    view(w - 146, top, 138, 62, EDGE - 58, base[k] - 24.5, 64, 28.75)
    return drawing(w, top + 64, out)


if __name__ == "__main__":
    open(sys.argv[2], "w").write(closeup(sys.argv[1]))
