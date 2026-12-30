//! Writes `VERSIONS` and `RECORDS` from the records under `versions/`, oldest first, and reads the pack.
use std::path::PathBuf;

fn main() {
    let folder = |set: &str| PathBuf::from(std::env::var(set).expect(set));
    let records = folder("CARGO_MANIFEST_DIR").join("versions");
    if let Err(error) = records::versions::write(&records, &folder("OUT_DIR")) {
        panic!("confirming-trait's records: {error}");
    }
    sentences::build();
}
