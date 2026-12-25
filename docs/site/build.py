#!/usr/bin/env python3
"""Builds mato's documentation pages from the rendered showcase and tutorial.

    build.py WORKDIR OUTDIR VERSION

WORKDIR holds showcase/ and tutorial/ as docs/site/build.sh leaves them
(sources, HTML, PDFs and pictures of them), and hero/ the start page's
pictures. OUTDIR gets index.html, showcase.html, syntax.html, style.html and
the files they show; nothing in it refers to a place outside.
"""
import html
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DOCS = Path(__file__).resolve().parent.parent

# title and a sentence for every showcase snippet, by file name
SNIPPETS = {
    "01-paragraphs": ("Paragraphs", "A blank line starts a paragraph. Single line breaks are only where the source was wrapped."),
    "02-headings": ("Headings", "Six levels; in the PDF four to six look like three. A slash inside a heading is text, a trailing <code>/name/</code> is an anchor."),
    "03-emphasis": ("Emphasis, code, quotes, dashes", "Italic, bold, both, code, typographic quotes, en and em dashes."),
    "04-small-caps": ("Small caps", "Braces set small capitals: capitals stay, lowercase letters become small capitals."),
    "05-figures": ("Old-style figures", "Digits in running text become old-style figures. Headings and code are left as they are and show the font's default figures (in Alegreya old-style as well)."),
    "06-footnotes": ("Footnotes", "Written right after the word, numbered and set at the foot of the page. Notes may contain markup and balanced parentheses."),
    "07-margin-notes": ("Margin notes", "A short note in the right margin, next to the line where it was written, or in the left one, beside the first line of its paragraph."),
    "08-drop-caps": ("Drop caps", "A percent sign before the first letter makes a two-line initial, two make it three lines deep."),
    "09-chapter-marks": ("Chapter marks", "A large letter in the right margin and a pale copy of it lower on the page, optionally colored."),
    "10-links": ("Links", "External links, addresses with parentheses, internal links to anchors. Clickable in the PDF, too."),
    "11-lists": ("Lists", "Items with <code>-</code> or <code>*</code>, nested by indentation."),
    "12-code-blocks": ("Code blocks", "Fenced blocks keep their text as it is."),
    "13-images": ("Images", "An image with a caption and a size in points, centered; it moves to the next page when it does not fit."),
    "14-commands": ("Commands", "A line starting with <code>//</code> is a command to the typesetter: a new page, space, lines to keep together. HTML leaves it out."),
    "15-meta-data": ("Meta data", "A block of <code>key: value</code> lines at the top. The HTML page takes the title, the PDF title and author."),
    "17-diagrams": ("Diagrams", "A <code>pikchr</code> code block is drawn as a diagram."),
    "18-tables": ("Tables, quotations, numbers", "Tables with columns aligned left, right or centered, quotations, numbered lists and lists to tick off, as on GitHub."),
    "19-citations": ("Citations and bibliography", "<code>[@key]</code> or <code>@key</code> cites a work from a <code>.bib</code> file, and <code>//bibliography</code> lists the works cited. By author and year, by number, or in notes."),
    "19-source-notes": ("Sources in notes", "With <code>--citations: footnotes</code> in the style sheet the works cited stand at the foot of the page, with <code>margin-notes</code> beside the text. The first note on a work names it in full."),
    "20-contents": ("Contents and page numbers", "<code>//toc</code> lists the headings below it with their pages, and a <code>#</code> in a link to a heading becomes its page number. A web page names the heading instead."),
    "21-numbered": ("Numbered figures and tables", "A <code>/name/</code> at the end of a caption gives a figure or table its number, and a <code>#</code> in a link to it becomes that number. The caption of a table or diagram is a paragraph below it that starts with a colon."),
    "22-index": ("Index", "<code>#(term)</code> marks a term, and <code>//index</code> lists them all with their pages. What stands before a <code>=</code> is shown in the text, what follows it goes into the index, with <code>&gt;</code> for a term below another. A web page names the sections."),
    "23-columns": ("Columns", "<code>//columns 2</code> sets what follows in two columns, which end level, and <code>//columns 1</code> goes back to one. For a whole text the style sheet says <code>body { columns: 2; }</code>."),
    "24-formulas": ("Formulas", "What stands between dollar signs is a formula, written as in LaTeX: one sign on each side in the line, two on a line of its own. A name behind it gives it a number to refer to."),
    "25-alerts": ("Alerts", "A quotation that begins with <code>[!NOTE]</code>, <code>[!TIP]</code>, <code>[!IMPORTANT]</code>, <code>[!WARNING]</code> or <code>[!CAUTION]</code> stands out, as on GitHub. The style sheet can change the colors."),
    "16-errors": ("Mistakes", "A mark without its partner stays text, and mato says where. The parser goes on with the rest."),
}

REPO = "https://github.com/sschober/mato"

# the styles of the start page's example, as `mato styles` lists them
# (without the slides)
STYLES = ["classic", "book", "modern", "letter"]

HEAD = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="mato sets Markdown as PDF pages with the typography of a book.">
<!-- generated by docs/site/build.py: edit the sources there -->
<link rel="icon" href="tomato.svg">
<link rel="stylesheet" href="site.css">
</head>
<body{body}>
{top}"""

TOP = """<header class="top">
<a class="logo" href="{up}index.html"><img src="{up}{logo}" alt="mato"></a>
<nav>{nav}</nav>
</header>
"""

NAV = [("tutorial/tutorial.html", "Tutorial"), ("showcase.html", "Showcase"), ("syntax.html", "Markup"),
       ("style.html", "Style sheets"), ("commands.html", "Commands"), ("typography.html", "Typography"), ("benchmarks.html", "Benchmarks"), ("accessibility.html", "Accessibility"), (REPO, "Source")]


def typographic(page):
    """curly quotes in the text, not in code and tags"""
    def text(t):
        t = re.sub(r"(?<=\w)'(?=\w)|(?<=s)'(?= )", "\u2019", t)
        return re.sub(r'(^|[\s(])"([^"<]+)"', "\\1\u201c\\2\u201d", t)
    parts = re.split(r"(<pre.*?</pre>|<code>.*?</code>|<script>.*?</script>|<[^>]+>)", page, flags=re.S)
    return "".join(p if p.startswith("<") else text(p) for p in parts)


def top(current, logo="logo.svg", up=""):
    """the head of every page; `up` leads from the page to index.html"""
    nav = "".join(
        f'<a href="{href if href == REPO else up + href}"{" aria-current=page" if href == current else ""}>{label}</a>'
        for href, label in NAV
    )
    return TOP.format(up=up, logo=logo, nav=nav)


def page(title, current, body, cls=""):
    foot = FOOT if current not in ("benchmarks.html", "typography.html") else FOOT.replace("The tutorial and every page shown here are", "The tutorial and mato's pages shown here are")
    return HEAD.format(title=html.escape(title), top=top(current, "logo-light.svg" if cls == "home" else "logo.svg"), body=f' class="{cls}"' if cls else "") + f"{typographic(body)}\n{typographic(foot)}</body>\n</html>\n"


FOOT = """<footer class="end">
<p>{version}. MIT licence. The tutorial and every page shown here are set by mato itself.</p>
</footer>
"""


# ---- a small Markdown reader, enough for docs/syntax.md ----

def in_colors(info, lines):
    """a code block as mato colors it"""
    text = "\n".join(lines)
    fence = "`" * 9
    with tempfile.NamedTemporaryFile("w", suffix=".md") as f:
        f.write(f"{fence}{info}\n{text}\n{fence}\n")
        f.flush()
        mato = os.environ.get("mato") or DOCS.parent / "target" / "release" / "mato"
        page = subprocess.run([mato, "html", "--no-style", f.name], capture_output=True, text=True, check=True).stdout
    code = re.search(r"<pre>.*</pre>", page, re.S)[0]
    assert html.unescape(re.sub(r"<[^>]+>", "", code)).strip("\n") == text.strip("\n"), text
    return code


def inline(text):
    codes = []

    def stash(m):
        codes.append(f"<code>{html.escape(m.group(2))}</code>")
        return f"\0{len(codes) - 1}\0"

    text = re.sub(r"(`+) ?(.+?) ?\1", stash, text)
    text = html.escape(text, quote=False)
    text = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"(?<![\w*])\*(?!\s)(.+?)(?<!\s)\*(?![\w*])", r"<em>\1</em>", text)
    text = re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", lambda m: f'<a href="{m.group(2)}">{m.group(1)}</a>', text)
    return re.sub(r"\0(\d+)\0", lambda m: codes[int(m.group(1))], text)


def slug(text):
    return re.sub(r"[^a-z0-9]+", "-", re.sub(r"<[^>]+>", "", text).lower()).strip("-")


def markdown(md):
    out, para, lines = [], [], md.splitlines()

    def flush():
        if para:
            out.append(f"<p>{inline(' '.join(para))}</p>")
            para.clear()

    i = 0
    while i < len(lines):
        line = lines[i]
        fence = re.match(r"^(`{3,})", line)
        if fence:
            flush()
            end, i = fence.group(1), i + 1
            block = []
            while i < len(lines) and lines[i].rstrip() != end:
                block.append(lines[i])
                i += 1
            out.append(in_colors(line.strip("`"), block))
            i += 1
            continue
        h = re.match(r"^(#{1,4}) (.*)", line)
        if h:
            flush()
            n = len(h.group(1))
            text = inline(h.group(2))
            out.append(f'<h{n} id="{slug(text)}">{text}</h{n}>')
        elif line.startswith("|"):
            flush()
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                cells = [c.strip() for c in lines[i].strip().strip("|").split("|")]
                if not all(re.fullmatch(r":?-+:?", c) for c in cells):
                    rows.append(cells)
                i += 1
            head = "".join(f"<th>{inline(c)}</th>" for c in rows[0])
            body = "".join("<tr>" + "".join(f"<td>{inline(c)}</td>" for c in r) + "</tr>" for r in rows[1:])
            out.append(f'<div class="table"><table><tr>{head}</tr>{body}</table></div>')
            continue
        elif re.match(r"^[-*] ", line):
            flush()
            items = []
            while i < len(lines) and (re.match(r"^[-*] ", lines[i]) or lines[i].startswith("  ")):
                if re.match(r"^[-*] ", lines[i]):
                    items.append(lines[i][2:].strip())
                else:
                    items[-1] += " " + lines[i].strip()
                i += 1
            out.append("<ul>" + "".join(f"<li>{inline(t)}</li>" for t in items) + "</ul>")
            continue
        elif re.match(r"^\d+\. ", line):
            flush()
            items = []
            while i < len(lines) and (re.match(r"^\d+\. ", lines[i]) or (items and lines[i].startswith("  "))):
                m = re.match(r"^\d+\. (.*)", lines[i])
                if m:
                    items.append(m.group(1).strip())
                else:
                    items[-1] += " " + lines[i].strip()
                i += 1
            out.append("<ol>" + "".join(f"<li>{inline(t)}</li>" for t in items) + "</ol>")
            continue
        elif not line.strip():
            flush()
        else:
            para.append(line.strip())
        i += 1
    flush()
    return "\n".join(out)


def png_width(path):
    """pixel width from the PNG header (the PNGs are rendered at 2x)"""
    with open(path, "rb") as f:
        return int.from_bytes(f.read(24)[16:20], "big")


# ---- pages ----

def snippets(src):
    """name, title, sentence, source and what `mato lint` says, for each"""
    for md in sorted(src.glob("[0-9]*.md")):
        title, note = SNIPPETS[md.stem]
        lint = src / f"{md.stem}.lint"
        msgs = [l for l in lint.read_text().splitlines() if l.strip()] if lint.exists() else []
        yield md.stem, title, note, md.read_text(), list(dict.fromkeys(msgs))


def showcase(work, out):
    src = work / "showcase"
    dst = out / "showcase"
    dst.mkdir(parents=True, exist_ok=True)
    for name in ["style.css", "drawing.svg"]:
        shutil.copy(src / name, dst / name)
    toc, sections = [], []
    for b, title, note, text, msgs in snippets(src):
        sid = b.split("-", 1)[1]
        toc.append(f'<li><a href="#{sid}">{html.escape(title)}</a></li>')
        for ext in [".md", ".html", ".pdf", ".png"]:
            shutil.copy(src / (b + ext), dst / (b + ext))
        own(dst / (b + ".html"))
        warn = f'<pre class="says">{html.escape(chr(10).join(msgs))}</pre>' if msgs else ""
        sections.append(
            f'<section class="feature" id="{sid}"><h2>{html.escape(title)}</h2>'
            f'<p>{note} <span class="also">As <a href="showcase/{b}.pdf">PDF</a>, as <a href="showcase/{b}.html">web page</a>.</span></p>'
            f'<div class="pair">{in_colors("markdown", text.split(chr(10)))}'
            f'<a class="sheet" href="showcase/{b}.pdf"><img src="showcase/{b}.png" alt="{html.escape(title)}, set by mato" '
            f'width="{png_width(src / f"{b}.png") // 2}" loading="lazy"></a></div>{warn}</section>'
        )
    body = f"""<main class="wide">
<h1>Showcase</h1>
<p class="lead">Everything mato's markup can do: what you write, and what mato makes of it.</p>
<ul class="toc">{"".join(toc)}</ul>
{"".join(sections)}
</main>"""
    (out / "showcase.html").write_text(page("Showcase, mato", "showcase.html", body))


def own(path):
    """a page published here asks no other server, for its readers' privacy"""
    text = path.read_text()
    other = re.search(r"""<(?:script|img|iframe|link)\b[^>]*(?:src|href)="(?:https?:)?//[^>]*|\bfrom\s*"https?:[^"]*|url\(['"]?(?:https?:)?//[^)]*""", text)
    assert not other, f"{path.name} loads {other.group(0)}"


def introduced(path):
    """every heading is followed by a sentence on what comes, not by an example, a table or a list"""
    heading, fence = None, None
    for line in path.read_text().split("\n"):
        mark = re.match(r"`{3,}|~{3,}", line)
        if fence:
            fence = None if line.strip() == fence else fence
            continue
        if re.match(r"#{1,6} ", line):
            assert not heading, f"{path.name}: no sentence after '{heading}'"
            heading = line
        elif line.strip():
            assert not heading or not (mark or re.match(r"\||[-*+] |\d+[.)] |!\[", line)), f"{path.name}: no sentence after '{heading}'"
            heading = None
        fence = mark[0] if mark else None


def tutorial(work, out):
    src = work / "tutorial"
    dst = out / "tutorial"
    dst.mkdir(parents=True, exist_ok=True)
    for f in src.iterdir():
        if f.suffix in (".md", ".html", ".pdf", ".css", ".bib"):
            shutil.copy(f, dst / f.name)
    # the page is mato's own, with its own style sheet: that now dresses a
    # box, and the site's head and foot stand around it
    f = dst / "tutorial.html"
    text = f.read_text()
    head, rest = text.split("<body>", 1)
    head, n = re.subn(r"^body(?=\s*\{)", ".doc", head, flags=re.M)
    assert n, "tutorial.html: no rule for body"
    head = head.replace("</head>", f"<style>\n{FRAME}{frame_rules()}\n</style>\n<link rel=\"icon\" href=\"../tomato.svg\">\n</head>", 1)
    rest = rest.replace("</body>", f"</div>\n{typographic(FOOT)}</body>", 1)
    pdf = '<p class="as-pdf"><a href="tutorial.pdf">This page as a PDF</a></p>'
    f.write_text(f'{head}<body>\n{top("tutorial/tutorial.html", up="../")}<div class="doc">\n{pdf}{rest}')
    own(f)


# the site's colors by the names site.css has for them, for the tutorial's
# head and foot, and what its own rules for paragraphs must not reach
FRAME = """body { margin: 0; }
.top, .end { --tomato: #c42c18; --line: var(--rule); --quiet: var(--muted); box-sizing: border-box; color: var(--text); font: 1.25rem/1.5 Alegreya, Georgia, serif; font-variant-numeric: oldstyle-nums; }
@media (prefers-color-scheme: dark) { .top, .end { --tomato: #ff7a62; } }
.end p, .as-pdf { text-indent: 0 !important; }
.as-pdf { text-align: right; }
"""


def frame_rules():
    """the rules of site.css for the head and the foot"""
    css = (DOCS / "site" / "site.css").read_text()
    return "\n".join(l.strip() for l in css.splitlines() if re.match(r"\.(top|end)\b", l))


def reference(out, name, title):
    text = (DOCS / f"{name}.md").read_text().replace("](style.md)", "](style.html)").replace("](style.md#", "](style.html#").replace("](syntax.md)", "](syntax.html)").replace("](syntax.md#", "](syntax.html#")
    if name == "syntax":
        commonmark(text)
    (out / f"{name}.html").write_text(page(f"{title}, mato", f"{name}.html", f"<main>\n{contents(markdown(text))}\n</main>"))


def commands(out):
    """the man pages, one after the other"""
    mato = os.environ.get("mato") or DOCS.parent / "target" / "release" / "mato"
    man = sorted((DOCS / "man").glob("*.md"), key=lambda f: (f.stem != "mato", f.stem))
    known, toc, parts = {f.stem for f in man}, [], []
    for f in man:
        text = f.read_text()
        name, says = re.search(r"^## NAME\n+(\S+) - (.*)$", text, re.M).groups()
        assert name == f.stem, f"{f.name}: its name is {name}"
        text = text[text.index("## SYNOPSIS"):]
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "page.md").write_text(text)
            subprocess.run([mato, "html", "--no-style", "--lang", "en", "page.md", "-o", "page.html"], cwd=d, capture_output=True, check=True)
            body = re.search(r"<body>(.*)</body>", (Path(d) / "page.html").read_text(), re.S)[1]
        body = re.sub(r'<span class="vspace"></span>', "", body)
        # a level lower, in ordinary letters, with anchors of their own
        body = re.sub(r"<h([2-5])[^>]*>(.*?)</h\1>", lambda m: f'<h{int(m[1]) + 1} id="{name}-{slug(m[2])}">{m[2].capitalize() if m[2].isupper() else m[2]}</h{int(m[1]) + 1}>', body)
        # links between them stay on the page, without the section of the manual
        body = re.sub(r'href="(mato(?:-[a-z]+)?)\.md"', lambda m: f'href="#{m[1]}"' if m[1] in known else m[0], body)
        body = re.sub(r"(>mato(?:-[a-z]+)?(?:</strong>)?)\(1\)</a>", r"\1</a>", body)
        body = re.sub(r"</?article>", "", body)
        title = name.replace("-", " ")
        toc.append(f'<li><a href="#{name}">{title}</a> {html.escape(says)}</li>')
        parts.append(f'<section class="command"><h2 id="{name}">{title}</h2><p>It {html.escape(says)}.</p>{body}</section>')
    lead = "<p>These are all commands of mato with their options. The same text is in the man pages: <code>man mato-epub</code> shows it in the terminal.</p>"
    (out / "commands.html").write_text(page("Commands, mato", "commands.html", f'<main>\n<h1>Commands</h1>\n{lead}\n<ul>{"".join(toc)}</ul>\n{"".join(parts)}\n</main>'))


def commonmark(text):
    """the numbers on the page are those that docs/benchmarks/commonmark.py has found"""
    result = json.loads((DOCS / "benchmarks" / "commonmark.json").read_text())
    found = result["sections"].values()
    good, total = sum(g for g, _ in found), sum(t for _, t in found)
    part = text[text.index("### CommonMark"):text.index("## Blocks")]
    rows = [tuple(map(int, m)) for m in re.findall(r"\| (\d+) of (\d+) \|", part)]
    assert (sum(g for g, _ in rows), sum(t for _, t in rows)) == (good, total), f"syntax.md: CommonMark is {good} of {total}, the table says otherwise"
    assert f"{result['figures']} more examples would count, {good + result['figures']} in all" in part, "syntax.md: CommonMark with figures"
    assert f"{total} examples" in part and f"\n{good} of them" in part and f"{100 * good / total:.0f} %" in part, "syntax.md: CommonMark's sums"


def contents(body):
    """with links to its sections before the first of them, as the showcase has them; a section
    that is nothing but its parts is there by these"""
    heads = re.findall(r'<h([23]) id="([^"]+)">(.*?)</h\1>(?=(\s*<h3)?)', body)
    links = [(sid, text) for n, sid, text, part in heads if n == "3" or not part]
    toc = "".join(f'<li><a href="#{sid}">{text}</a></li>' for sid, text in links)
    return body.replace("<h2 ", f'<ul class="toc">{toc}</ul>\n<h2 ', 1)


PROGRAMS = {"mato": "mato", "groff": "groff", "latex": "LuaLaTeX, microtype", "latex-plain": "LuaLaTeX, plain", "pdflatex": "pdfLaTeX, other font"}


def seconds(s):
    return f"{s * 1000:.0f} ms" if s < 1 else f"{s:.1f} s"


def bars(times, label, names=PROGRAMS):
    """a bar for each program, with its number beside it"""
    most = max(t["median"] for t in times.values())
    rows = "".join(
        f'<tr{" class=own" if p == "mato" else ""}><th scope="row">{name}</th><td><span class="bar" style="width:{max(100 * times[p]["median"] / most, .4):.1f}%"></span></td>'
        f'<td class="n" title="{seconds(times[p]["min"])} to {seconds(times[p]["max"])}">{seconds(times[p]["median"])}</td></tr>'
        for p, name in names.items() if p in times)
    return f'<table class="bars"><caption>{label}</caption>{rows}</table>'


def benchmarks(out):
    """benchmarks.md and typography.md, with the results of docs/benchmarks/run.sh"""
    src = DOCS / "benchmarks"
    r = json.loads((src / "results.json").read_text())
    (out / "benchmarks").mkdir(exist_ok=True)
    for p in ("mato", "groff", "latex"):
        for f in (f"{p}.pdf", f"{p}.webp"):
            shutil.copy(src / f, out / "benchmarks" / f)
    for p in ("mato", "latex"):
        for kind in ("webp", "pdf"):
            shutil.copy(src / f"thesis-{p}.{kind}", out / "benchmarks")
    for p in PROGRAMS:
        if (src / f"closeup-{p}.svg").exists():
            shutil.copy(src / f"closeup-{p}.svg", out / "benchmarks")
    pages = r["pages"]
    cols = [p for p in PROGRAMS if p in pages]
    rows = [
        ("Space between words, on average", lambda m: f'{m["mean"] * 100:.0f} %'),
        ("Lines with spaces over 150 %", lambda m: f'{m["over150"]} %'),
        ("Lines with spaces over 200 %", lambda m: f'{m["over200"]} %'),
        ("Lines with spaces under 75 %", lambda m: f'{m["under75"]} %'),
        ("Widest line", lambda m: f'{m["widest"][-1][0] * 100:.0f} %'),
        ("Lines that end in a hyphen", lambda m: f'{m["hyphens"]} %'),
        ("Three hyphens or more below each other", lambda m: m["hyphen_runs"]),
        ("Paragraphs that end in a short single word", lambda m: m["short_last"]),
        ("Lines that stick out of the margin", lambda m: m["sticking_out"]),
        ("Badness score, less is better", lambda m: f'<strong>{m["badness"][-1]:.0f}</strong>'),
        ("Pages", lambda m: m["pages"]),
    ]
    table = '<div class="table"><table class="numbers"><thead><tr><td></td>' + "".join(f'<th scope="col">{PROGRAMS[p]}</th>' for p in cols) + "</tr></thead><tbody>"
    table += "".join(f'<tr><th scope="row">{name}</th>' + "".join(f"<td>{f(pages[p])}</td>" for p in cols) + "</tr>" for name, f in rows)
    table += f'<tr><th scope="row">Size of the PDF</th>' + "".join(f'<td>{r["bytes"][p] / 1000:.0f} kB</td>' for p in cols) + "</tr></tbody></table></div>"
    sheets = '<div class="sheets">' + "".join(
        f'<figure><a href="benchmarks/{p}.pdf"><img src="benchmarks/{p}.webp" alt="Page 2, set by {name}" width="1283" height="1819"></a><figcaption>{name}</figcaption></figure>'
        for p, name in (("mato", "mato"), ("groff", "groff"), ("latex", "LuaLaTeX with microtype"))) + "</div>"
    looks_like = {
        "mato": ("mato", "No space stands out. T and h are one letter. The hyphen and the commas hang over the edge, so the edge looks straight."),
        "latex": ("LuaLaTeX with microtype", "Just as even, with two hyphens where mato needs one, and the spaces after commas a little tighter. T and h are joined, and hyphens and commas hang out."),
        "latex-plain": ("LuaLaTeX, plain", "Whole lines are a little too wide, and the next one is not. T and h are joined, but nothing hangs over the edge, so a hyphen leaves a small dent in it."),
        "groff": ("groff", "Wide gaps from edge to edge, next to lines that are fine. T and h stand apart, and nothing hangs over the edge."),
    }
    closeups = '<div class="closeups">' + "".join(
        f'<figure><img src="benchmarks/closeup-{p}.svg" alt="A paragraph set by {name}, its uneven spaces in color; below it, larger, the word Thickness and the ends of two lines" loading="lazy"><figcaption><strong>{name}.</strong> {says}</figcaption></figure>'
        for p, (name, says) in looks_like.items()) + "</div>"
    key = '<p class="key">' + " ".join(f'<span><i style="background:{c}"></i> {what}</span>' for c, what in (
        ("#ff9a86", "over 175 %"), ("#ffd58a", "over 133 %"), ("#a9cdf5", "under 80 % of the font's own space"))) + "</p>"
    t = r["thesis"]
    names = {"mato": "mato, 1 run", "pdflatex": f'pdfLaTeX, {t["pdflatex"]["runs"]} runs', "latex": f'LuaLaTeX, {t["latex"]["runs"]} runs'}
    looks = "".join(
        f'<figure class="spread"><a href="benchmarks/thesis-{p}.pdf"><img src="benchmarks/thesis-{p}.webp" alt="Contents, a page with a picture and the index, set by {name}"></a><figcaption><a href="benchmarks/thesis-{p}.pdf">{name}</a>, {t[q]["pages"]} pages, {t[q]["bytes"] / 1e6:.1f} MB</figcaption></figure>'
        for p, q, name in (("mato", "mato", "mato"), ("latex", "pdflatex", "pdfLaTeX")))
    v = r["versions"]
    d = json.loads((src / "pandoc.json").read_text())
    own = json.loads((src / "commonmark.json").read_text())["sections"].values()
    engines = {"mato": "mato", "typst-fonts": "Typst, one folder", "typst": "Typst, all fonts", "pdflatex": "pdfLaTeX, other font", "latex": "LuaLaTeX"}
    kinds = {"mato": "mato, web page", "html-pandoc": "Pandoc, web page", "epub-mato": "mato, e-book", "epub-pandoc": "Pandoc, e-book"}
    web = d["seconds"]["book"]
    set_by = {"mato": "mato", "latex": "Pandoc, LuaLaTeX", "typst-fonts": "Pandoc, Typst"}
    compared = '<div class="table"><table class="numbers"><thead><tr><td></td>' + "".join(f'<th scope="col">{n}</th>' for n in set_by.values()) + "</tr></thead><tbody>"
    compared += "".join(f'<tr><th scope="row">{name}</th>' + "".join(f'<td>{f(d["pages"][p])}</td>' for p in set_by) + "</tr>" for name, f in rows) + "</tbody></table></div>"
    filled(out, "benchmarks", "Benchmarks", {
        "pandoc line": bars(d["seconds"]["line"], "A single line; all but mato through Pandoc", engines),
        "pandoc chapters": bars(d["seconds"]["chapters"], "Four chapters; all but mato through Pandoc", engines),
        "pandoc book": bars(d["seconds"]["book"], "The whole book; all but mato through Pandoc", engines),
        "pandoc web": bars({p: web["html-mato" if p == "mato" else p] for p in kinds}, "The whole book as a web page and as an e-book", kinds),
        "pandoc quality": compared,
        "pandoc commonmark": f'{d["commonmark"]["commonmark"]} of {d["commonmark"]["of"]}',
        "pandoc markdown": f'{d["commonmark"]["markdown"]}',
        "mato commonmark": f'{sum(good for good, _ in own)}',
        "chapters": bars(r["seconds"]["chapters"], f'Four chapters, {r["words"]["chapters"]:,} words'),
        "book": bars(r["seconds"]["book"], f'The whole book, {r["words"]["book"]:,} words'),
        "thesis": bars(r["seconds"]["thesis"], "The thesis, from nothing to the finished PDF", names), "thesis pages": looks,
        "versions": f'<p>{html.escape(v["mato"])}, {html.escape(v["groff"])}, {html.escape(v["latex"])}; {html.escape(v["computer"].replace("(R)", "").replace("(TM)", ""))}. For the part on Pandoc {html.escape(", ".join(d["versions"][:3]))}.</p>',
    })
    hard = json.loads((src / "hard.json").read_text())
    names = {"mato": "mato", "latex": "LuaLaTeX with microtype", "latex-sloppy": "LuaLaTeX, <code>\\sloppy</code>", "groff": "groff"}

    def column(case, p, m):
        shutil.copy(src / f"hard-{case}-{p}.svg", out / "benchmarks")
        many = m["sticking_out"] > m["lines"] / 20
        says = [f'{m["over200"]:.0f} % of the full lines with spaces over 200 %', f'{m["hyphens"] * m["justified"] / m["lines"]:.0f} % end in a hyphen']
        says.append(f'{m["sticking_out"]:,} of {m["lines"]:,} stick out' if many else f'score {m["badness"][-1]:,.0f}')
        alt = re.sub("<.*?>", "", names[p])
        return f'<figure><img src="benchmarks/hard-{case}-{p}.svg" alt="The paragraph set by {alt}" loading="lazy"><figcaption><strong>{names[p]}.</strong> {", ".join(says)}.</figcaption></figure>'

    columns = {case: f'<div class="columns">{"".join(column(case, p, m) for p, m in c["programs"].items())}</div>' for case, c in hard.items()}
    filled(out, "typography", "Typography", {"quality": table, "pages": sheets, "closeups": key + closeups, **columns})
    filled(out, "accessibility", "Accessibility", {})


def filled(out, name, title, fill):
    """a page from NAME.md, with a block for each [[MARK]] in it"""
    text = markdown((DOCS / "site" / f"{name}.md").read_text())
    for what, block in fill.items():
        mark = f"<p>[[{what}]]</p>"
        # (a number stands within its sentence)
        mark = mark if mark in text else f"[[{what}]]"
        assert mark in text, what
        text = text.replace(mark, block)
    (out / f"{name}.html").write_text(page(f"{title}, mato", f"{name}.html", f'<main class="bench">\n{text}\n</main>'))


def index(work, out):
    hero = work / "hero"
    (out / "hero").mkdir(exist_ok=True)
    for f in [*hero.glob("*.webp"), *hero.glob("*.pdf")]:
        shutil.copy(f, out / "hero" / f.name)
    pick = "".join(f'<button type="button" data-style="{s}" aria-pressed="{str(s == STYLES[0]).lower()}">{s}</button>' for s in STYLES)
    source = in_colors("markdown", (hero / "tomato.md").read_text().rstrip().split("\n")).replace("<pre>", '<pre class="source">')
    body = f"""<section class="hero">
<div class="words">
<h1>Markdown, typeset like a book</h1>
<p class="lead">You write plain text. mato breaks the paragraphs, hyphenates, kerns, places the notes and writes the PDF, in a few milliseconds and without TeX or a browser.</p>
{source}
</div>
<div class="set">
<div class="pick" role="group" aria-label="Style of the page">{pick}</div>
<a class="page" href="hero/classic.pdf"><img src="hero/classic.webp" alt="The text beside it, set by mato in the style classic" width="1300" height="1664"></a>
</div>
</section>
<main class="start">
<section>
<h2>Install it</h2>
<pre><code>cargo install --git {REPO} matoset
mato fonts install
mato hello.md</code></pre>
<p>The second line fetches the free fonts the styles use. The third writes <code>hello.pdf</code>; <code>mato -w hello.md</code> does so again whenever you save.</p>
</section>
<section class="close">
<h2>Look closely</h2>
<figure><img src="hero/figures.webp" alt="Old-style figures and small capitals in a line of text"><figcaption>Figures and abbreviations sit in the line like the words around them, and letters that would collide are joined.</figcaption></figure>
<figure><img src="hero/paragraph.webp" alt="A narrow justified paragraph with even spaces"><figcaption>Each paragraph is broken as a whole, so that even a narrow column has no holes in it.</figcaption></figure>
<figure><img src="hero/margin.webp" alt="A paragraph with a large initial and notes in both margins"><figcaption>Notes stand beside the line they belong to, on either side.</figcaption></figure>
</section>
<section>
<h2>Slides, too</h2>
<p>With <code>mato --style slides talk.md</code> every heading starts a new slide. Three colors in your style sheet change them all.</p>
<img class="slides" src="slides.png" alt="Six slides set by mato">
</section>
<section>
<h2>Your page, in CSS</h2>
<p>Put a <code>style.css</code> next to the text. It starts from one of the styles and says what is different; the same sheet dresses the page that <code>mato html</code> writes.</p>
<pre><code>@import "book";

@page {{ size: A5; margin: 2cm; }}
body  {{ font: 11pt/15pt Alegreya; }}
h2    {{ color: #D3321D; }}</code></pre>
</section>
<section>
<h2>Read on</h2>
<dl>
<dt><a href="tutorial/tutorial.html">Tutorial</a></dt><dd>From a first document to a page with everything on it. Also <a href="tutorial/tutorial.pdf">as a PDF</a>.</dd>
<dt><a href="showcase.html">Showcase</a></dt><dd>Every feature with its source and the set page.</dd>
<dt><a href="syntax.html">Markup</a></dt><dd>Each mark with its exact rules, and the few differences from GitHub's Markdown.</dd>
<dt><a href="style.html">Style sheets</a></dt><dd>What a style sheet can set.</dd>
<dt><a href="typography.html">Typography</a></dt><dd>One paragraph set by mato, groff and LaTeX, from close by and in numbers.</dd>
<dt><a href="benchmarks.html">Benchmarks</a></dt><dd>How long mato, groff, LaTeX and Pandoc take for the same text.</dd>
<dt><a href="accessibility.html">Accessibility</a></dt><dd>What screen readers find in the PDFs and web pages.</dd>
</dl>
</section>
</main>
<script>
const link = document.querySelector('.page'), img = link.querySelector('img');
document.querySelectorAll('.pick button').forEach(b => {{
  const src = 'hero/' + b.dataset.style + '.webp';
  b.addEventListener('pointerenter', () => {{ new Image().src = src; }});
  b.addEventListener('click', () => {{
    document.querySelectorAll('.pick button').forEach(o => o.setAttribute('aria-pressed', o === b));
    img.src = src;
    img.alt = 'The text beside it, set by mato in the style ' + b.dataset.style;
    link.href = 'hero/' + b.dataset.style + '.pdf';
  }});
}});
</script>"""
    (out / "index.html").write_text(page("mato: Markdown, typeset like a book", "index.html", body, "home"))


def github(work, docs, assets):
    """docs/showcase.md: the showcase for reading on GitHub"""
    pics = assets / "showcase"
    shutil.rmtree(pics, ignore_errors=True)
    pics.mkdir(parents=True)
    out = ["# Showcase", "", "What you write, and what mato sets. The sources are in [showcase/](showcase); this page is",
           "made from them by `docs/site/build.sh --pictures`.", ""]
    for b, title, note, text, msgs in snippets(work / "showcase"):
        shutil.copy(work / "showcase" / f"{b}.png", pics / f"{b}.png")
        note = re.sub(r"</?code>", "`", note)
        ticks = "`" * max(3, *(len(m) + 1 for m in re.findall("`{3,}", text)), 3)
        out += [f"## {title}", "", note, "", f"{ticks}text", text.rstrip(), ticks, "",
                f'<img src="../assets/showcase/{b}.png" alt="{title}, set by mato" width="{png_width(pics / f"{b}.png") // 2}">', ""]
        if msgs:
            out += ["`mato lint` says:", "", "```text", *msgs, "```", ""]
    (docs / "showcase.md").write_text("\n".join(out).rstrip() + "\n")


if __name__ == "__main__":
    work, out = Path(sys.argv[1]), Path(sys.argv[2])
    VERSION = sys.argv[3] if len(sys.argv) > 3 else "mato"
    if out.name == "assets":  # build.sh --pictures
        github(work, DOCS, out)
        sys.exit()
    FOOT = FOOT.format(version=html.escape(VERSION))
    out.mkdir(parents=True, exist_ok=True)
    for f in ["logo.svg", "logo-light.svg", "tomato.svg", "slides.png"]:
        shutil.copy(DOCS.parent / "assets" / f, out / f)
    shutil.copy(DOCS / "site" / "site.css", out / "site.css")
    shutil.copytree(DOCS / "fonts", out / "fonts", dirs_exist_ok=True)
    showcase(work, out)
    for source in [*DOCS.glob("*.md"), *DOCS.glob("tutorial/*.md"), DOCS.parent / "README.md"]:
        introduced(source)
    tutorial(work, out)
    reference(out, "syntax", "Markup")
    reference(out, "style", "Style sheets")
    commands(out)
    benchmarks(out)
    index(work, out)
