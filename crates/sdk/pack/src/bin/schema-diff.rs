//! `schema-diff [--decoded | --sent | --met | --back] OLD NEW`: how NEW's interface differs from OLD's, whole, or as a caller built
//! against OLD reads (--decoded) or sends (--sent) it; --met: each request of OLD that NEW reads or answers otherwise; --back: whether
//! OLD runs again over the rows NEW wrote. `--delivered HANDS TAKES`: whether a protocol role's program reads what a crosspond hands
//! it. Exits 1 when it reads otherwise, 2 on an error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use borsh::schema::BorshSchemaContainer;
use pack::{Difference, Interface};

type Walked =
    fn(&BorshSchemaContainer, &BorshSchemaContainer) -> Result<Vec<Difference>, &'static str>;

type Compared = fn(&Path, &Path) -> pack::Result<bool>;

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (compared, paths): (Compared, _) = match args.split_first() {
        Some((flag, rest)) if flag.as_os_str() == "--decoded" => (decoded, rest),
        Some((flag, rest)) if flag.as_os_str() == "--sent" => (sent, rest),
        Some((flag, rest)) if flag.as_os_str() == "--met" => (met, rest),
        Some((flag, rest)) if flag.as_os_str() == "--back" => (back, rest),
        Some((flag, rest)) if flag.as_os_str() == "--delivered" => (delivered, rest),
        _ => (whole, args.as_slice()),
    };
    let [old, new] = paths else {
        eprintln!(
            "usage: schema-diff [--decoded | --sent | --met | --back | --delivered] OLD NEW (each a program's .wasm or what schemas wrote of it)"
        );
        return ExitCode::from(2);
    };
    match compared(old, new) {
        Ok(breaks) => ExitCode::from(u8::from(breaks)),
        Err(error) => {
            eprintln!("schema-diff: {error}");
            ExitCode::from(2)
        }
    }
}

fn whole(old: &Path, new: &Path) -> pack::Result<bool> {
    compare(old, new, pack::differences)
}

fn decoded(old: &Path, new: &Path) -> pack::Result<bool> {
    compare(old, new, pack::decoded)
}

fn sent(old: &Path, new: &Path) -> pack::Result<bool> {
    compare(old, new, pack::sent)
}

fn delivered(hands: &Path, takes: &Path) -> pack::Result<bool> {
    let read = |path: &Path| -> pack::Result<_> {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        pack::delivered(&bytes).map_err(|error| format!("{}: {error}", path.display()).into())
    };
    let (handed, taken) = (read(hands)?, read(takes)?);
    println!("hands: {}", hands.display());
    println!("takes: {}", takes.display());
    if handed.is_none() {
        println!("! delivered: the code that hands a delivery records no shape of it");
    }
    if taken.is_none() {
        println!("! delivered: the code that takes a delivery records no shape of it");
    }
    let (Some(handed), Some(taken)) = (handed, taken) else {
        return Ok(true);
    };
    let found = pack::deliveries(&handed, &taken);
    for difference in &found {
        println!("{difference}");
    }
    Ok(found
        .iter()
        .any(|difference| difference.change.is_refused()))
}

fn met(old: &Path, new: &Path) -> pack::Result<bool> {
    let (was, is) = both(old, new)?;
    let met = pack::met(&was.schema, &is.schema, &is.answers)?;
    for (request, difference) in &met {
        println!("met {request}: {difference}");
    }
    println!("{} requests meet a difference", met.len());
    Ok(false)
}

fn back(old: &Path, new: &Path) -> pack::Result<bool> {
    let (was, is) = both(old, new)?;
    println!("way back: {}", pack::runs_again(&was.schema, &is.schema)?);
    Ok(false)
}

fn both(old: &Path, new: &Path) -> pack::Result<(Interface, Interface)> {
    let read = |path: &Path| -> pack::Result<Interface> {
        let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        pack::interface(&bytes).map_err(|error| format!("{}: {error}", path.display()).into())
    };
    let (was, is) = (read(old)?, read(new)?);
    println!("old: {} ({})", old.display(), built(&was));
    println!("new: {} ({})", new.display(), built(&is));
    Ok((was, is))
}

fn compare(old: &Path, new: &Path, walked: Walked) -> pack::Result<bool> {
    let (was, is) = both(old, new)?;
    let found = walked(&was.schema, &is.schema)?;
    for difference in &found {
        println!("{difference}");
    }
    let breaking = found
        .iter()
        .filter(|difference| difference.change.is_refused())
        .count();
    let summary = match (found.len(), breaking) {
        (0, _) => "the interfaces are the same".to_owned(),
        (all, 0) => format!(
            "{all} differences, each appended or retired: old bytes of every variant still there read the same"
        ),
        (all, breaking) => {
            format!(
                "{all} differences, {breaking} of them (!) refused: what is in use reads otherwise or is gone"
            )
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
