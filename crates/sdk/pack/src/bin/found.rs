//! `found CONFIG OUT BUILT [PACKED...]`: writes the founding CONFIG names into OUT, each program and
//! view it offers taken from BUILT, and each its catalog says is packed elsewhere from the first PACKED
//! folder that holds it. With no PACKED those are left out; with one, a missing one is refused.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [config, out, built, packed @ ..] = args.as_slice() else {
        eprintln!("usage: found CONFIG OUT BUILT [PACKED...]");
        return ExitCode::from(2);
    };
    match pack::found(config, built, packed, out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("found: {error}");
            ExitCode::FAILURE
        }
    }
}
