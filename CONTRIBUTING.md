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

GitHub runs these tests for every push on Linux (`.github/workflows/ci.yml`), and once a
week on a Mac (`mac.yml`), if it has one free.

## Making a release

1. Raise the version in `Cargo.toml` and write its part of `CHANGELOG.md`.
2. `docs/site/build.sh --pictures`, if what the pictures show has changed.
3. `git tag v0.14.0 && git push origin v0.14.0`, with the new version.

4. On a Mac: `.github/mac.sh v0.14.0`. Add the files it makes to the release.
5. For package managers: `.github/packages.sh 0.14.0 DIR` writes the files for the AUR and a
   Homebrew tap with the release's checksums; `cargo publish` puts the crate `matoset` on crates.io.

The tag starts `.github/workflows/release.yml`: it runs the tests, builds `mato`
for Linux and publishes the release with the changelog's text. Without a Mac,
start the workflow "Mac" on GitHub by hand, for the tag; it adds the programs itself,
once GitHub has a Mac free.

[doc/internals.md](doc/internals.md) explains how mato is built.

Please keep a change to one thing, add a test where you can, and
describe in the commit message what changes for someone using mato.
