//! `pack [--warns] [--view WASM] [--commit ID --repo NAME] BUILT NAME OUT`: the program NAME's code as
//! BUILT holds it, with its warning module where it has one, its view and every part its crate wrote,
//! and its code id. `pack --alone [--commit ID --repo NAME] VIEW OUT`: the code of a view with no
//! program behind it, stamped as a program's is.

use std::path::Path;
use std::process::ExitCode;

use pack::{Built, Source};

const USAGE: &str = "usage: pack [--warns] [--view WASM] [--commit ID --repo NAME] BUILT NAME OUT, \
                     or pack --alone [--commit ID --repo NAME] VIEW OUT";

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
    let (mut warns, mut alone) = (false, false);
    let mut rest = args;
    while let [flag, after @ ..] = rest {
        let slot = match flag.as_str() {
            "--warns" => {
                (warns, rest) = (true, after);
                continue;
            }
            "--alone" => {
                (alone, rest) = (true, after);
                continue;
            }
            "--view" => &mut view,
            "--commit" => &mut commit,
            "--repo" => &mut repo,
            _ => break,
        };
        let [value, after @ ..] = after else {
            return Err(USAGE.into());
        };
        if slot.replace(value).is_some() {
            return Err(format!("{flag} is given twice").into());
        }
        rest = after;
    }
    let source = match (commit, repo) {
        (Some(commit), Some(repo)) => Some(Source {
            repo: repo.clone(),
            commit: commit.clone(),
        }),
        (None, None) => None,
        _ => return Err("--commit and --repo go together".into()),
    };
    let (packed, out) = match rest {
        [code, out] if alone & !warns & view.is_none() => {
            let code = std::fs::read(code).map_err(|error| format!("{code}: {error}"))?;
            let packed = match &source {
                Some(source) => pack::embed_source(&code, source)?,
                None => code,
            };
            (packed, out)
        }
        [built, name, out] if !alone => {
            let built = Built::read(Path::new(built), name, view.map(Path::new), warns)?;
            (built.pack(source.as_ref())?, out)
        }
        _ => return Err(USAGE.into()),
    };
    let id = pack::code_id(&packed)?;
    std::fs::write(out, &packed).map_err(|error| format!("{out}: {error}"))?;
    println!("code id: {} {out}", abi::hex(id.digest()));
    Ok(())
}
