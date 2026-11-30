# binaries

Here, you can find the source of the programs that are part of mato:

- `matogrout` - typesets markdown itself and writes a PDF through gropdf_zig (`-w` watches)
- `matopdf` - a markdown to PDF transformer through groff/mom
- `matogro` - prints the groff/mom source `matopdf` would set
- `matohtml` - a markdown to HTML transformer
- `matofmt` - a markdown formatter
- `matolint` - reports broken markup without rendering
- `matoedit` - opens an editor next to a live PDF preview (`matogrout -w`)
- `matochk` - checks that gropdf_zig, the fonts and the hyphenation patterns are installed
