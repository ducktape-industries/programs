//! `schema-diff [--decoded | --sent | --met] OLD NEW`: how NEW's interface differs from OLD's, whole, or
//! as a caller built against OLD reads (--decoded) or sends (--sent) it; --met: each request of OLD that
//! NEW reads or answers otherwise. Exits 1 when NEW reads an old byte otherwise, 2 on an error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pack::{Change, Interface};

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (walked, paths) = match args.split_first() {
        Some((flag, rest)) if flag.as_os_str() == "--decoded" => (Walked::Decoded, rest),
        Some((flag, rest)) if flag.as_os_str() == "--sent" => (Walked::Sent, rest),
        Some((flag, rest)) if flag.as_os_str() == "--met" => (Walked::Met, rest),
        _ => (Walked::Whole, args.as_slice()),
    };
    let [old, new] = paths else {
        eprintln!(
            "usage: schema-diff [--decoded | --sent | --met] OLD NEW (each a program's .wasm or a .schema file)"
        );
        return ExitCode::from(2);
    };
    match compare(old, new, walked) {
        Ok(breaks) => ExitCode::from(u8::from(breaks)),
        Err(error) => {
            eprintln!("schema-diff: {error}");
            ExitCode::from(2)
        }
    }
}

enum Walked {
    Whole,
    Decoded,
    Sent,
    Met,
}

fn compare(old: &Path, new: &Path, walked: Walked) -> pack::Result<bool> {
    let read = |path: &Path| -> pack::Result<Interface> {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        pack::interface(&bytes).map_err(|error| format!("{}: {error}", path.display()).into())
    };
    let (was, is) = (read(old)?, read(new)?);
    println!("old: {} ({})", old.display(), built(&was));
    println!("new: {} ({})", new.display(), built(&is));
    if let Walked::Met = walked {
        let met = pack::met(&was.schema, &is.schema, &is.answers)?;
        for (request, difference) in &met {
            println!("met {request}: {difference}");
        }
        println!("{} requests meet a difference", met.len());
        return Ok(false);
    }
    let found = match walked {
        Walked::Whole | Walked::Met => pack::differences(&was.schema, &is.schema)?,
        Walked::Decoded => pack::decoded(&was.schema, &is.schema)?,
        Walked::Sent => pack::sent(&was.schema, &is.schema)?,
    };
    for difference in &found {
        println!("{difference}");
    }
    let breaking = found
        .iter()
        .filter(|difference| difference.change == Change::Breaking)
        .count();
    let summary = match (found.len(), breaking) {
        (0, _) => "the interfaces are the same".to_owned(),
        (all, 0) => format!(
            "{all} differences, each appended or retired: old bytes of every variant still there read the same"
        ),
        (all, breaking) => {
            format!("{all} differences, {breaking} of them (!) read old bytes otherwise")
        }
    };
    println!("{summary}");
    Ok(breaking > 0)
}

fn built(interface: &Interface) -> String {
    match (&interface.source, interface.code) {
        (Some(source), _) => format!("built from {}@{}", source.repo, source.commit),
        (None, true) => "code that names no commit it was built from".to_owned(),
        (None, false) => "a schema file".to_owned(),
    }
}
