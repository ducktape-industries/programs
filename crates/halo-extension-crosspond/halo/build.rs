//! Writes `VERSIONS` and `RECORDS`, the letter formats this relay reads and writes, from the
//! records under `versions/`, oldest first.
use std::path::PathBuf;

fn main() {
    let folder = |set: &str| PathBuf::from(std::env::var(set).expect(set));
    let records = folder("CARGO_MANIFEST_DIR").join("versions");
    let out = folder("OUT_DIR");
    if let Err(error) = protocol::versions::write(&records, &out) {
        panic!("crosspond's letter records: {error}");
    }
}
