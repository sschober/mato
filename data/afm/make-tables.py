#!/usr/bin/env python3
"""Builds agl.txt and decomposed.txt from their original sources:

  agl.txt         the Adobe Glyph List (glyphlist.txt from
                  https://github.com/adobe-type-tools/agl-aglfn, BSD-3-Clause)
  decomposed.txt  the canonical decompositions of UnicodeData.txt
                  (https://www.unicode.org/Public/17.0.0/ucd/, Unicode-3.0)

usage: make-tables.py glyphlist.txt UnicodeData.txt OUTDIR

The output is what matofont needs to write font descriptions as groff's
afmtodit does: glyph name -> code points, and every code point with a
canonical decomposition -> that decomposition, expanded until no part
decomposes further. Three glyph names keep the Greek letter rather than
the symbol (Delta 0394, Omega 03A9, mu 03BC), as groff names them.
"""
import sys

GREEK = {"Delta": "0394", "Omega": "03A9", "mu": "03BC"}


def agl(path):
    out = []
    for line in open(path, encoding="utf-8"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        name, codes = line.split(";")
        codes = GREEK.get(name, codes.replace(" ", "_"))
        out.append(f"{name} {codes}")
    return out


def decomposed(path):
    dec = {}
    for line in open(path, encoding="utf-8"):
        f = line.split(";")
        if f[1].startswith("<") or not f[5] or f[5].startswith("<"):
            continue
        dec[f[0]] = f[5].split()

    def expand(code):
        return [c for part in dec.get(code, [code]) for c in (expand(part) if part in dec else [part])]

    return [f"{c} {'_'.join(expand(c))}" for c in dec]


def main():
    glyphlist, unicodedata, outdir = sys.argv[1:4]
    with open(f"{outdir}/agl.txt", "w") as o:
        o.write("# PostScript glyph name -> Unicode (hex, '_' between code points).\n")
        o.write("# Made by make-tables.py from the Adobe Glyph List (agl-aglfn,\n")
        o.write("# BSD-3-Clause, see sources/agl-aglfn-LICENSE.md); Delta, Omega and mu\n")
        o.write("# are the Greek letters.\n")
        o.write("\n".join(agl(glyphlist)) + "\n")
    with open(f"{outdir}/decomposed.txt", "w") as o:
        o.write("# Unicode code point -> its canonical decomposition, fully expanded\n")
        o.write("# (hex, '_'). Made by make-tables.py from UnicodeData.txt of Unicode\n")
        o.write("# 17.0.0 (Unicode-3.0, see sources/unicode-LICENSE.txt).\n")
        o.write("\n".join(decomposed(unicodedata)) + "\n")


main()
