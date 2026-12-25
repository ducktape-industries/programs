//! A programs link's label read the way a view reads it: through programs' own schema, page by page.
use super::*;

fn link(name: &str) -> Vec<String> {
    let parts = std::iter::once("program").chain(name.split('/'));
    parts.map(str::to_owned).collect()
}

fn labels(store: &MockHost, height: u64, paths: &[Vec<String>]) -> Vec<Option<String>> {
    let reader = env(height, Origin::Root);
    let read = |path: &Vec<String>| {
        let one = std::slice::from_ref(path);
        let labels = conformance::labels::read::<Programs>(store, reader.clone(), one, 1);
        assert_eq!(labels.len(), 1, "{path:?}");
        labels[0].1.clone()
    };
    paths.iter().map(read).collect()
}

fn reads_as(store: &MockHost, height: u64, name: &str) -> Option<String> {
    labels(store, height, &[link(name)]).remove(0)
}

#[test]
fn a_link_to_a_program_or_a_view_reads_as_its_name_without_its_owner() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    for (name, label) in [("boot", "boot"), ("lens", "lens"), ("o/new", "new")] {
        for height in [1, 5] {
            assert_eq!(reads_as(&store, height, name).as_deref(), Some(label));
        }
    }
}

#[test]
fn a_link_to_a_name_nobody_holds_or_to_no_name_reads_as_none() {
    let (store, _) = founded();
    let paths = [
        link("o/nobody"),
        link("new"),
        vec!["program".to_owned()],
        vec!["boot".to_owned()],
        vec!["other".to_owned(), "boot".to_owned()],
        Vec::new(),
    ];
    assert_eq!(labels(&store, 1, &paths), vec![None; paths.len()]);
}

#[test]
fn a_link_from_before_a_rename_reads_as_the_name_the_program_runs_under_now() {
    let (store, _) = founded();
    let to_start = Change::Rename {
        from: "boot".into(),
        to: "o/start".into(),
    };
    schedule(&store, 5, to_start).unwrap();
    assert_eq!(reads_as(&store, 4, "boot").as_deref(), Some("boot"));
    let renamed = || {
        for name in ["boot", "o/start"] {
            assert_eq!(reads_as(&store, 5, name).as_deref(), Some("start"));
        }
    };
    renamed();
    fold_to(&store, 5);
    renamed();
}

#[test]
fn a_link_to_a_removed_program_still_reads_as_its_name() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    schedule(&store, 6, Change::Remove("o/new".into())).unwrap();
    fold_to(&store, 6);
    assert_eq!(programs(&store, 7), ["boot"]);
    assert_eq!(reads_as(&store, 7, "o/new").as_deref(), Some("new"));
}
