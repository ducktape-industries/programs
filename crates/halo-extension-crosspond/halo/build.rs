//! Writes `VERSIONS` and `RECORDS`, the letter formats this relay reads and writes, from the
//! records under `versions/`, oldest first.
use std::path::{Path, PathBuf};

fn main() {
    let records = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    if let Err(error) = protocol::versions::write(&records, &out) {
        panic!("crosspond's letter records: {error}");
    }
}
