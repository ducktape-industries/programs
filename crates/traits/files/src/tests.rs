//! The recorded versions of the trait, each grown only at its end, and the newest the types here.
use std::path::Path;

use program::within::{Within, record};

#[test]
fn a_path_is_kept_by_its_own_key_or_by_that_of_a_folder_above_it() {
    let ways = |path| crate::way_up(path).collect::<Vec<_>>();
    assert_eq!(ways("/docs/a/b.md"), ["/docs/a/b.md", "/docs/a", "/docs"]);
    assert_eq!(ways("/docs"), ["/docs"]);
    assert_ne!(crate::item("/docs"), crate::item("/docs/a"));
}

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}
