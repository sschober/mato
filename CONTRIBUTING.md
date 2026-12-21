# Contributing to mato

Thank you for looking! Bug reports, documents that mato sets badly,
and pull requests are all welcome.

## Reporting a problem

Please include the Markdown (a short piece is enough), the `preamble.mom`
if you use one, the output of `mato --version` and `mato check`, and,
for a typesetting problem, a screenshot of the page.

## Working on the code

```sh
cargo build --release
cargo test --release
```

`cargo test` runs the unit tests, the reference outputs of the
documentation (`tests/docs.rs`; after an intended change:
`UPDATE_GOLDEN=1 cargo test --release --test docs`) and the bench
(`tests/bench.rs`), which sets a set of documents and compares every line
with troff's frozen output. The bench and the typography tests need the
fonts (`mato fonts install`).

[doc/internals.md](doc/internals.md) explains how mato is built: the
parser, mato's own typesetter in `src/render/grout/`, the PDF writer in
`src/gropdf/`, fonts and hyphenation patterns.

Please keep a change to one thing, add a test where you can, and
describe in the commit message what changes for someone using mato.
