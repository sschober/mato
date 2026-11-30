//! groutlines FILE.grout: the output lines of a grout file, as the bench
//! fixtures keep them (see tests/bench.rs)
fn main() {
    let path = std::env::args().nth(1).expect("usage: groutlines FILE.grout");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    print!("{}", mato::render::grout::replay::format(&mato::render::grout::replay::lines(&String::from_utf8_lossy(&bytes))));
}
