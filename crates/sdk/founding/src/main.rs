//! `founding config [--anchors FILE] RELEASE OUT`: the config this repository's founding is found from
//! (`pack`'s `found`), offering the networks FILE names. `founding pack --commit ID [--view VIEW] RELEASE OUT
//! [NAME...]`: each program or view listed alone that is named, with VIEW in place of the view it packs, or
//! everything the catalog offers, packed from what `make wasm-modules` built and stamped with the commit.

use std::path::Path;
use std::process::ExitCode;

use pack::Source;

const USAGE: &str = "usage: founding config [--anchors FILE] RELEASE OUT | founding pack --commit ID [--view VIEW] RELEASE OUT [NAME...]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("founding: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> founding::Result<()> {
    let path = Path::new::<str>;
    match args {
        ["config", "--anchors", anchors, release, out] => {
            founding::config(path(release), Some(path(anchors)), path(out))
        }
        ["config", release, out] => founding::config(path(release), None, path(out)),
        ["pack", "--commit", commit, rest @ ..] => {
            let source = Source {
                repo: founding::REPO.into(),
                commit: (*commit).into(),
            };
            match rest {
                ["--view", _, _, _] => Err("a view is named for the one program it rides".into()),
                ["--view", view, release, out, named @ ..] => {
                    founding::pack_each(path(release), path(out), named, Some(view), &source)
                }
                [release, out] => founding::pack_offered(path(release), path(out), &source),
                [release, out, named @ ..] => {
                    founding::pack_each(path(release), path(out), named, None, &source)
                }
                _ => Err(USAGE.into()),
            }
        }
        _ => Err(USAGE.into()),
    }
}
