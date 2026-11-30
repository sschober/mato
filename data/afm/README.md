# Tables for matofont

`matofont` (see `src/otf.rs` and `src/afm.rs`) writes groff font
descriptions from OpenType/TrueType fonts (or AFM files) as fontforge and
groff's `afmtodit` would. It reads these files at run time; they are data,
not part of mato's code, and keep the licenses of where they come from:

| File | What | From |
|------|------|------|
| `text.map` | PostScript glyph name -> groff character name | groff 1.24.2, `font/devpdf/map/text.map` (GPL-3.0-or-later, part of GNU groff) |
| `text.enc` | the encoding of groff's text fonts | groff 1.24.2, `font/devpdf/enc/text.enc` (GPL-3.0-or-later, part of GNU groff) |
| `agl.txt` | glyph name -> Unicode | the table `%AGL_to_unicode` in groff 1.24's `afmtodit`, derived there from the Adobe Glyph List (agl-aglfn, BSD-3-Clause) with a few groff changes |
| `decomposed.txt` | Unicode -> decomposition | the table `%unicode_decomposed` in groff 1.24's `afmtodit`, derived there from Unicode 17.0.0's `UnicodeData.txt` |

`mato-install-fonts.sh` passes them to `matofont`, so making a font needs no
groff installation.
