//! prints the parse tree of a file (or stdin) as `Debug`, one Cat part
//! per line: `cargo run --release --example tree -- FILE`
use std::io::Read;

fn main() {
    let mut input = String::new();
    match std::env::args().nth(1) {
        Some(p) => input = std::fs::read_to_string(p).expect("read"),
        None => {
            std::io::stdin().read_to_string(&mut input).expect("stdin");
        }
    }
    let tree = mato::parser::Parser::parse(&input);
    println!("{tree:#?}");
}
