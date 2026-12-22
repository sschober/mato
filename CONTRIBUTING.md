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
fonts (`mato fonts install`). The typography test judges the line breaking of
a large bench that is not public; without it, it only prints its numbers.

GitHub runs these tests for every push (`.github/workflows/ci.yml`).

## Making a release

1. Raise the version in `Cargo.toml` and write its part of `CHANGELOG.md`.
2. `docs/site/build.sh --pictures`, if what the pictures show has changed.
3. `git tag v0.14.0 && git push origin v0.14.0`, with the new version.

The tag starts `.github/workflows/release.yml`: it runs the tests, builds `mato`
for Linux and macOS and publishes the release with the changelog's text.

[doc/internals.md](doc/internals.md) explains how mato is built.

Please keep a change to one thing, add a test where you can, and
describe in the commit message what changes for someone using mato.
