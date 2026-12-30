//! `found [--released RELEASED] CONFIG OUT BUILT [PACKED...]`: writes the founding CONFIG names into OUT,
//! each program and view it offers taken from RELEASED where that folder holds it by its id, then from
//! BUILT, or from the first PACKED folder that holds it where its catalog says it is packed elsewhere.
//! With no PACKED those are left out; with one, a missing one is refused. With RELEASED, so is one that
//! founding.toml runs and RELEASED lacks, and one that RELEASED lacks and that asks the codes beside it
//! for what they do not know.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (released, rest) = match args.as_slice() {
        [flag, folder, rest @ ..] if flag == Path::new("--released") => {
            (Some(folder.as_path()), rest)
        }
        rest => (None, rest),
    };
    let [config, out, built, packed @ ..] = rest else {
        eprintln!("usage: found [--released RELEASED] CONFIG OUT BUILT [PACKED...]");
        return ExitCode::from(2);
    };
    let codes = pack::Codes {
        built,
        packed,
        released,
    };
    match pack::found(config, codes, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("found: {error}");
            ExitCode::FAILURE
        }
    }
}
