//! `pack [--warns] [--view WASM --interfaces NAMESPACE=FOLDER..] [--commit ID --repo NAME] BUILT NAME OUT`:
//! the program NAME's code as BUILT holds it, with its warning module where it has one, its view and every
//! part its crate wrote, and its code id. `pack --alone [--interfaces NAMESPACE=FOLDER..] [--commit ID
//! --repo NAME] VIEW OUT`: the code of a view with no program behind it, stamped as a program's is. Each
//! FOLDER holds the interfaces of NAMESPACE's programs that the view asks, by their crates' names, and
//! `=FOLDER` those of programs with no namespace; `--interfaces` is given once for each.

use std::path::Path;
use std::process::ExitCode;

use pack::{Built, Interfaces, Source, View};

const USAGE: &str = "usage: pack [--warns] [--view WASM --interfaces [NAMESPACE]=FOLDER..] \
                     [--commit ID --repo NAME] BUILT NAME OUT, or pack --alone \
                     [--interfaces [NAMESPACE]=FOLDER..] [--commit ID --repo NAME] VIEW OUT";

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
    let mut interfaces = Vec::new();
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
            "--interfaces" => {
                let [given, after @ ..] = after else {
                    return Err(USAGE.into());
                };
                let (namespace, folder) = given.split_once('=').ok_or(USAGE)?;
                interfaces.push(Interfaces {
                    namespace: namespace.to_owned(),
                    folder: folder.into(),
                });
                rest = after;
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
    let of_code = |code| View {
        code,
        interfaces: &interfaces,
    };
    let (packed, out) = match rest {
        [code, out] if alone & !warns & view.is_none() => {
            (pack::alone(of_code(Path::new(code)), source.as_ref())?, out)
        }
        [built, name, out] if !alone => {
            let built = Built::read(
                Path::new(built),
                name,
                view.map(Path::new).map(of_code),
                warns,
            )?;
            (built.pack(source.as_ref())?, out)
        }
        _ => return Err(USAGE.into()),
    };
    let id = pack::code_id(&packed)?;
    std::fs::write(out, &packed).map_err(|error| format!("{out}: {error}"))?;
    println!("code id: {} {out}", abi::hex(id.digest()));
    Ok(())
}
