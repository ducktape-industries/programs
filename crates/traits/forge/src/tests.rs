//! The recorded versions of the trait, each grown only at its end, and the newest the types here.
use std::path::Path;

use program::within::{Within, record};

use crate::links::ChangeLinked;

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(crate::Op::records(), &record::<crate::Op>(), &versions);
}

#[test]
fn what_is_announced_only_grows() {
    assert_eq!(
        describe::variants::<crate::Watched>(),
        [
            "Moved",
            "Opened",
            "-",
            "Closed",
            "Merged",
            "Reviewed",
            "-",
            "Dispatched",
            "Status",
            "Edited",
            "Head",
            "Staged",
            "Left",
        ]
    );
}

#[test]
fn a_link_names_a_change_as_people_wrote_it_and_nothing_else_does() {
    let read = |path: &str| {
        let path: Vec<String> = path.split('/').map(str::to_owned).collect();
        ChangeLinked::read(&path)
    };
    let change = |repo: &str, n, message| {
        let repo = repo.to_owned();
        Some(ChangeLinked { repo, n, message })
    };
    assert_eq!(read("bakery/change/7"), change("bakery", 7, None));
    assert_eq!(read("bakery/7"), change("bakery", 7, None));
    assert_eq!(
        read("~21/bakery/change/7/3"),
        change("~21/bakery", 7, Some(3))
    );
    for other in [
        "bakery",
        "bakery/7/3",
        "bakery/change/opening",
        "bakery/commit/7",
        "~21/7",
    ] {
        assert_eq!(read(other), None, "{other}");
    }
}
