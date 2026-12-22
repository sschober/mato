# Contributing to mato

Thank you for looking! Bug reports, documents that mato sets badly,
and pull requests are all welcome.

## Reporting a problem

Please include the Markdown (a short piece is enough), the `style.css`
if you use one, the output of `mato --version` and `mato check`, and,
for a typesetting problem, a screenshot of the page.

## Working on the code

```sh
cargo build --release
cargo test --release
```

`cargo test` runs the unit tests, compares the HTML of the documentation with
`docs/expected/` (`tests/docs.rs`) and sets the documents of the bench
(`tests/bench.rs`), comparing every line with the one kept in
`tests/bench/`. After an intended change, `UPDATE_GOLDEN=1 cargo test
--release --test docs` (or `--test bench`) writes the new state; look at the
diff before you commit it. The bench and the typography tests need the
fonts (`mato fonts install`).

[doc/internals.md](doc/internals.md) explains how mato is built.

Please keep a change to one thing, add a test where you can, and
describe in the commit message what changes for someone using mato.
