//! The recorded versions of the trait, each grown only at its end, and the newest the types here.
use std::path::Path;

use program::within::{Within, record};

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}
