//! Writes the faces the program brings (`faces.rs`) for `src/lib.rs` to carry.
use std::path::PathBuf;

mod faces;

fn main() {
    let set = |name: &str| PathBuf::from(std::env::var_os(name).expect("cargo sets it"));
    let folder = set("CARGO_MANIFEST_DIR").join("../assets/faces");
    println!("cargo::rerun-if-changed={}", folder.display());
    let packed = faces::packed(&folder);
    std::fs::write(set("OUT_DIR").join("faces"), packed).expect("the faces are written");
}
