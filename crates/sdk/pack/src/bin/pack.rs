//! `pack [--warns] [--view WASM] [--commit ID --repo NAME] BUILT NAME OUT`: the program NAME's code as
//! BUILT holds it, with its warning module where it has one, its view and every part its crate wrote,
//! and its code id.

use std::path::Path;
use std::process::ExitCode;

use pack::{Built, Source};

const USAGE: &str = "usage: pack [--warns] [--view WASM] [--commit ID --repo NAME] BUILT NAME OUT";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pack: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> pack::Result<()> {
    let (mut view, mut commit, mut repo) = (None, None, None);
    let (warns, mut rest) = match args {
        [flag, after @ ..] if flag == "--warns" => (true, after),
        _ => (false, args),
    };
    while let [flag, value, after @ ..] = rest {
        let slot = match flag.as_str() {
            "--view" => &mut view,
            "--commit" => &mut commit,
            "--repo" => &mut repo,
            _ => break,
        };
        if slot.replace(value).is_some() {
            return Err(format!("{flag} is given twice").into());
        }
        rest = after;
    }
    let [built, name, out] = rest else {
        return Err(USAGE.into());
    };
    let source = match (commit, repo) {
        (Some(commit), Some(repo)) => Some(Source {
            repo: repo.clone(),
            commit: commit.clone(),
        }),
        (None, None) => None,
        _ => return Err("--commit and --repo go together".into()),
    };
    let built = Built::read(Path::new(built), name, view.map(Path::new), warns)?;
    let packed = built.pack(source.as_ref())?;
    let id = pack::code_id(&packed)?;
    std::fs::write(out, &packed).map_err(|error| format!("{out}: {error}"))?;
    println!("code id: {} {out}", abi::hex(id.digest()));
    Ok(())
}
