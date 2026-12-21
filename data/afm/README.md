# Tables for matofont

`matofont` (see `src/otf.rs` and `src/afm.rs`) writes groff font
descriptions from OpenType/TrueType fonts (or AFM files) as fontforge and
groff's `afmtodit` would. It reads these files at run time; they are data,
not part of mato's code, and keep the licences of where they come from:

| File | What | From | Licence |
|------|------|------|---------|
| `text.map` | PostScript glyph name -> groff character name | GNU groff 1.24.2, `font/devpdf/map/text.map`, unchanged | GPL-3.0-or-later ([sources/GPL-3.0.txt](sources/GPL-3.0.txt)) |
| `text.enc` | the encoding of groff's text fonts | GNU groff 1.24.2, `font/devpdf/enc/text.enc`, unchanged | GPL-3.0-or-later ([sources/GPL-3.0.txt](sources/GPL-3.0.txt)) |
| `agl.txt` | glyph name -> Unicode | made by [make-tables.py](make-tables.py) from the Adobe Glyph List (agl-aglfn) | BSD-3-Clause ([sources/agl-aglfn-LICENSE.md](sources/agl-aglfn-LICENSE.md)) |
| `decomposed.txt` | Unicode -> canonical decomposition | made by [make-tables.py](make-tables.py) from Unicode 17.0.0's `UnicodeData.txt` | Unicode-3.0 ([sources/unicode-LICENSE.txt](sources/unicode-LICENSE.txt)) |

`text.map` and `text.enc` are the only GPL files in mato; they are read at
run time, not compiled in. (`src/afm.rs` makes the descriptions afmtodit
makes, but was written from groff_font(5) and afmtodit(1) and checked
only against outputs; it shares no code with afmtodit.) Font descriptions
must use groff's character names and encoding to be read by groff as
well, which is why they are groff's own tables.

`make-tables.py glyphlist.txt UnicodeData.txt .` makes `agl.txt` and
`decomposed.txt` again (for a new Unicode version, say).
