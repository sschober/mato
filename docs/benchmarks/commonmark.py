"""How much of CommonMark mato reads as it is meant: the examples of the
specification, set by `mato html` and compared with the HTML given there.

    python3 docs/benchmarks/commonmark.py spec.json [--show SECTION | --failed]

spec.json is https://spec.commonmark.org/0.31.2/spec.json. Compared is what a
browser makes of the two: the elements with their texts, addresses and
titles. mato's own classes and ids do not count, nor empty paragraphs, nor
space between blocks. mato sets typographic quotes and dashes, which CommonMark
leaves to the program ("smart punctuation"): they count as the plain ones.
The result goes to commonmark.json beside this file.
"""
import collections
import concurrent.futures
import html
import html.parser
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import urllib.parse

HERE = pathlib.Path(__file__).parent
MATO = HERE.parent.parent / "target" / "release" / "mato"
BLOCKS = {"p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "blockquote", "pre", "hr", "table", "div", "figure"}
VOID = {"br", "hr", "img", "input"}
PLAIN = str.maketrans({"\u201c": '"', "\u201d": '"', "\u2018": "'", "\u2019": "'"})


class Page(html.parser.HTMLParser):
    """the elements as a list of events, with a paragraph closed by the block that starts in it"""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.events, self.open = [], []

    def handle_starttag(self, tag, attrs):
        # (nothing in Markdown makes one; mato does, for figures and the space after a heading)
        if tag == "span":
            return
        if tag in BLOCKS and "p" in self.open:
            self.close("p")
        keep = {"a": ("href", "title"), "img": ("src", "alt", "title"), "ol": ("start",), "code": ("class",)}.get(tag, ())
        a = {k: v or "" for k, v in attrs if k in keep}
        for k in ("href", "src"):
            if k in a:
                a[k] = urllib.parse.unquote(a[k])
        if tag == "code" and not a.get("class", "").startswith("language-"):
            a.pop("class", None)
        self.events.append(("<", tag, tuple(sorted(a.items()))))
        if tag not in VOID:
            self.open.append(tag)

    def close(self, tag):
        while self.open:
            t = self.open.pop()
            self.events.append((">", t))
            if t == tag:
                break

    def handle_endtag(self, tag):
        if tag in self.open:
            self.close(tag)

    def handle_data(self, text):
        self.events.append(("t", text, "pre" in self.open))


def seen(page):
    p = Page()
    p.feed(page)
    while p.open:
        p.close(p.open[-1])
    # texts joined, with the space in them as a browser shows it
    out = []
    for e in p.events:
        if e[0] == "t" and out and out[-1][0] == "t":
            out[-1] = ("t", out[-1][1] + e[1], e[2])
        else:
            out.append(e)
    out = [("t", (e[1] if e[2] else re.sub(r"[ \t\n]+", " ", e[1])).translate(PLAIN).replace("\u2014", "---").replace("\u2013", "--"), e[2]) if e[0] == "t" else e for e in out]
    block = lambda e: e is None or (e[0] != "t" and e[1] in BLOCKS | {"br"})
    done = []
    for i, e in enumerate(out):
        if e[0] == "t" and not e[2]:
            text = e[1]
            if block(out[i - 1] if i else None):
                text = text.lstrip(" ")
            if block(out[i + 1] if i + 1 < len(out) else None):
                text = text.rstrip(" ")
            if not text:
                continue
            e = ("t", text)
        elif e[0] == "t":
            e = ("t", e[1].rstrip("\n"))
        if e == (">", "p") and done and done[-1][:2] == ("<", "p"):
            done.pop()
            continue
        done.append(e)
    return done


def without_figures(page):
    """an image is a figure with a caption in mato: only the image"""
    figure = re.compile(r"(</p>)?\s*<figure[^>]*>((?:<a [^>]*>)?<img[^>]*>(?:</a>)?)(?:<figcaption>(?:(?!<figure|</figcaption>).)*</figcaption>)?</figure>(?:(\s*)<p>)?", re.S)
    while figure.search(page):
        # (in the paragraph of the text around it)
        page = figure.sub(lambda m: ("" if m[1] else "<p>") + m[2] + ("</p>" if m[3] is None else m[3]), page)
    return page


def mato(text, work, n):
    f = pathlib.Path(work) / f"{n}.md"
    f.write_text(text)
    r = subprocess.run([MATO, "html", "--no-style", f], capture_output=True, text=True, timeout=20)
    m = re.search(r"<article>\n(.*)\n\s*</article>", r.stdout, re.S)
    return m.group(1) if m else f"FAILED: {r.stderr}"


def main():
    examples = json.loads(pathlib.Path(sys.argv[1]).read_text())
    with tempfile.TemporaryDirectory() as work, concurrent.futures.ThreadPoolExecutor(4) as pool:
        pages = list(pool.map(lambda e: mato(e["markdown"], work, e["example"]), examples))
    total, good, failed, figures = collections.Counter(), collections.Counter(), [], 0
    for e, page in zip(examples, pages):
        total[e["section"]] += 1
        if seen(page) == seen(e["html"]):
            good[e["section"]] += 1
        else:
            failed.append((e, page))
            figures += seen(without_figures(page)) == seen(e["html"])
    if len(sys.argv) > 2:
        for e, page in failed:
            if sys.argv[2] == "--failed" or e["section"] == sys.argv[3]:
                print(f'--- {e["example"]} {e["section"]}\n{e["markdown"]!r}\n  spec {e["html"]!r}\n  mato {page!r}')
        return
    for s in total:
        print(f"{good[s]:4} of {total[s]:4}  {s}")
    print(f"{sum(good.values()):4} of {len(examples):4}  all, {100 * sum(good.values()) / len(examples):.1f} %")
    print(f"{figures:4} more, with a figure taken as the image it holds")
    (HERE / "commonmark.json").write_text(json.dumps({"version": "0.31.2", "figures": figures, "sections": {s: [good[s], total[s]] for s in total}}, indent=1) + "\n")


main()
