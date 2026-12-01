# binaries

Here, you can find the source of the programs that are part of mato:

- `matogrout` - typesets markdown itself and writes a PDF (`-w` watches)
- `matogropdf` - groff's intermediate output to PDF, as a filter (`groff -Z … | matogropdf`)
- `matogro` - prints groff/mom source, to compare `matogrout` with groff
- `matohtml` - a markdown to HTML transformer
- `matofmt` - a markdown formatter
- `matolint` - reports broken markup without rendering
- `matoedit` - opens an editor next to a live PDF preview (`matogrout -w`)
- `matochk` - checks that the fonts and the hyphenation patterns are installed
- `matofont` - makes a groff font description from an OpenType/TrueType font or an AFM file
