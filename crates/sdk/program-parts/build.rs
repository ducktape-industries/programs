//! Writes `linked.rs`, which main.rs includes: the writer of the one program this build's feature names.

#[allow(dead_code)]
#[path = "../founding/src/derive.rs"]
mod derive;

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let programs: Vec<String> = env::vars()
        .filter_map(|(key, _)| Some(key.strip_prefix("CARGO_FEATURE_")?.to_lowercase()))
        .map(|feature| feature.replace('_', "-"))
        .collect();
    let linked = match programs.as_slice() {
        [] => "None".to_owned(),
        [program] => format!("Some(parts::main::<{}>)", derive::program_type(program)),
        several => panic!(
            "program-parts writes one program's parts, so one feature: {}",
            several.join(", ")
        ),
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let linked = format!("const LINKED: Option<fn(&str) -> ExitCode> = {linked};\n");
    fs::write(out.join("linked.rs"), linked).expect("OUT_DIR takes linked.rs");
}
