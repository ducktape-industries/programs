//! `founding --commit ID [--packed DIR] [--anchors FILE] [--view VIEW] RELEASE OUT [PROGRAM...]`: writes the founding bundle, with the programs packed outside this repository from DIR in it and its catalog and the networks FILE names offered, or, given programs or views listed alone, only each one's packed code (`make wasm-program`), with VIEW in place of the view it packs.
//! Each code is stamped as built from the commit.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use founding::Source;

const USAGE: &str = "usage: founding --commit ID [--packed DIR] [--anchors FILE] [--view VIEW] RELEASE_DIR OUT_DIR [PROGRAM...]";

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let commit = match args.as_slice() {
        [flag, commit, ..] if flag.as_os_str() == "--commit" => commit.to_str(),
        _ => None,
    };
    let Some(commit) = commit else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let source = Source {
        repo: founding::REPO.into(),
        commit: commit.into(),
    };
    let args = &args[2..];
    let (packed, args) = match args {
        [flag, dir, rest @ ..] if flag.as_os_str() == "--packed" => (Some(dir.as_path()), rest),
        rest => (None, rest),
    };
    let (anchors, args) = match args {
        [flag, file, rest @ ..] if flag.as_os_str() == "--anchors" => (Some(file.as_path()), rest),
        rest => (None, rest),
    };
    let (view, args) = match args {
        [flag, view, rest @ ..] if flag.as_os_str() == "--view" => {
            let Some(view) = view.to_str() else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            (Some(view), rest)
        }
        rest => (None, rest),
    };
    let [release, out, programs @ ..] = args else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let written = match programs {
        [] if view.is_some() => Err("a view is named for the one program it rides".into()),
        [] => founding::bundle(release, out, &source, packed, anchors),
        named => each(release, out, named, view, &source),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("founding: {error}");
            ExitCode::FAILURE
        }
    }
}

fn each(
    release: &Path,
    out: &Path,
    programs: &[PathBuf],
    view: Option<&str>,
    source: &Source,
) -> founding::Result<()> {
    std::fs::create_dir_all(out)?;
    for program in programs {
        let program = program.to_str().ok_or("a program's name is UTF-8")?;
        let packed = founding::pack(release, program, view, source)?;
        std::fs::write(out.join(format!("{program}.wasm")), packed)?;
    }
    Ok(())
}
