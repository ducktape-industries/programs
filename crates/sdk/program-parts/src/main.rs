//! `program-parts FOLDER CRATE`: writes every part (`parts::PARTS`) of the program this was built with
//! into FOLDER for tools/pack.sh. CRATE is its crate's folder, whose README.md is its guide.

use std::process::ExitCode;

include!(concat!(env!("OUT_DIR"), "/linked.rs"));

fn main() -> ExitCode {
    match LINKED.zip(std::env::args().nth(2)) {
        Some((write, home)) => write(&home),
        None => {
            eprintln!("usage: cargo run -p program-parts --features PROGRAM -- FOLDER CRATE");
            ExitCode::FAILURE
        }
    }
}
