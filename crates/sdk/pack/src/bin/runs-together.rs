//! `runs-together RUNNING [NAME NEW]`: each code of a network that gets no answer it can read from another as they run,
//! by the list RUNNING (`pack::together::listed`); with NAME and NEW, what that code of NAME would add to them.
//! Exits 1 where it names any, 2 on an error.
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use pack::together::{Says, Unmet, listed, unmet, unmet_since};

fn main() -> ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let found = match args.as_slice() {
        [running] => listed(running).map(|running| unmet(&running)),
        [running, name, new] => since(running, name, new),
        _ => {
            eprintln!("usage: runs-together RUNNING [NAME NEW]");
            return ExitCode::from(2);
        }
    };
    match found {
        Ok(found) => {
            for one in &found {
                println!("! {one}");
            }
            println!("{} asked in vain", found.len());
            ExitCode::from(u8::from(!found.is_empty()))
        }
        Err(error) => {
            eprintln!("runs-together: {error}");
            ExitCode::from(2)
        }
    }
}

fn since(running: &Path, name: &Path, new: &Path) -> pack::Result<Vec<Unmet>> {
    let name = name.to_str().ok_or("the name is no text")?;
    let code = std::fs::read(new).map_err(|error| format!("{}: {error}", new.display()))?;
    unmet_since(listed(running)?, name, Says::read(name, &code)?)
}
