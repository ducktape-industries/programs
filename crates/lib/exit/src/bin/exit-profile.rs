//! exit-profile <published.json | -> <agreement-secret-file>: prints the sing-box profile a phone runs
//! through an exit, from the file the exit publishes and the phone's agreement secret (32 bytes or 64
//! hex digits); a phone the file doesn't list exits non-zero.
use std::io::Read as _;
use std::process::ExitCode;

use exit::published::Public;

const USAGE: &str = "usage: exit-profile <published.json | -> <agreement-secret-file>";

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(profile) => {
            println!("{profile}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("exit-profile: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<String, String> {
    let [published, secret] = args.as_slice() else {
        return Err(USAGE.to_owned());
    };
    let text = read(published)?;
    let public: Public =
        serde_json::from_slice(&text).map_err(|why| format!("{published}: {why}"))?;
    let bytes = std::fs::read(secret).map_err(|why| format!("{secret}: {why}"))?;
    let secret =
        secret_of(&bytes).ok_or_else(|| format!("{secret}: not 32 bytes or 64 hex digits"))?;
    let profile = exit::phone::profile_of(&public, &secret).map_err(|why| why.to_string())?;
    serde_json::to_string_pretty(&profile).map_err(|why| why.to_string())
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    if path != "-" {
        return std::fs::read(path).map_err(|why| format!("{path}: {why}"));
    }
    let mut text = Vec::new();
    (std::io::stdin().read_to_end(&mut text)).map_err(|why| format!("stdin: {why}"))?;
    Ok(text)
}

fn secret_of(bytes: &[u8]) -> Option<[u8; 32]> {
    if let Ok(raw) = <[u8; 32]>::try_from(bytes) {
        return Some(raw);
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    exit::unhex(text)?.try_into().ok()
}
