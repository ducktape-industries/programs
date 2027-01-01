use std::collections::BTreeMap;

use ::program::{MockHost, code};

use super::{ada, ask, commit, head, host, put};
use crate::extensions::ENTRIES_A_RUN;
use crate::state::{
    BY_EXTENSION, COUNT, DATED_TO, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk, newest_first,
};
use crate::tour::ROWS_A_RUN;
use crate::*;

pub(super) fn pages(host: &MockHost, extension: &str, limit: u64) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let query = Query::FindByExtension {
            extension: extension.into(),
            page: PageRequest {
                after,
                limit: Some(limit),
            },
        };
        let Reply::Listing { snapshot, entries } = ask(host, query).unwrap() else {
            panic!("not a listing")
        };
        assert_eq!(snapshot, head(host));
        pages.push(entries.items.into_iter().map(|entry| entry.path).collect());
        let Some(next) = entries.next else {
            return pages;
        };
        after = Some(next);
    }
}

fn found(host: &MockHost, extension: &str) -> Vec<String> {
    pages(host, extension, 100).concat()
}

fn change(host: &MockHost, changes: Vec<Change>) {
    commit(host, ada(), head(host), changes).unwrap();
}

fn moved(from: &str, to: &str) -> Change {
    Change::Move {
        from: from.into(),
        to: to.into(),
    }
}

fn forget_the_index(host: &MockHost) {
    super::names::forget_the_names(host);
    let exec = host.exec(ada());
    for (path, row) in EXTENSION_OF.all(&exec).unwrap() {
        EXTENSION_OF.remove(&exec, &path);
        BY_EXTENSION.remove(&exec, &(row.extension, newest_first(row.created), path));
    }
    EXTENSION_WALK.remove(&exec);
}

fn refused(host: &MockHost, extension: &str) {
    let (extension, page) = (extension.to_owned(), PageRequest::default());
    let find = Query::FindByExtension {
        extension: extension.clone(),
        page: page.clone(),
    };
    for query in [find, Query::WithExtension { extension, page }] {
        assert_eq!(ask(host, query).unwrap_err().code, code::WRONG_STATE);
    }
}

fn step(host: &MockHost) -> bool {
    crate::extensions::index_page(&host.exec(ada()), 1).unwrap()
}

fn walk(host: &MockHost) {
    while step(host) {}
}

#[test]
fn a_page_answers_the_files_of_one_extension_newest_created_first() {
    let host = host();
    let first = vec![
        put(&host, "/shared/design/b.grida", "b"),
        put(&host, "/shared/design/a.grida", "a"),
        put(&host, "/shared/notes.md", "n"),
        put(&host, "/shared/.grida", "a hidden name"),
        put(&host, "/shared/trailing.", "no extension"),
    ];
    commit(&host, ada(), None, first).unwrap();
    change(&host, vec![put(&host, "/home/ada/c.tar.grida", "c")]);
    assert_eq!(
        pages(&host, "grida", 2),
        [
            vec!["/home/ada/c.tar.grida", "/shared/design/a.grida"],
            vec!["/shared/design/b.grida"],
        ]
    );
    assert_eq!(found(&host, "md"), ["/shared/notes.md"]);
    assert!(found(&host, "gri").is_empty());
    let query = Query::FindByExtension {
        extension: "md".into(),
        page: PageRequest::default(),
    };
    let Reply::Listing { entries, .. } = ask(&host, query).unwrap() else {
        panic!("not a listing")
    };
    let [entry] = entries.items.as_slice() else {
        panic!("{entries:?}")
    };
    assert!(matches!(
        entry.node,
        Node::File {
            size: 1,
            exec: false,
            ..
        }
    ));
}

#[test]
fn rewriting_or_moving_a_file_keeps_when_it_was_created() {
    let host = host();
    commit(
        &host,
        ada(),
        None,
        vec![put(&host, "/shared/old.grida", "o")],
    )
    .unwrap();
    change(&host, vec![put(&host, "/shared/new.grida", "n")]);
    change(&host, vec![put(&host, "/shared/old.grida", "rewritten")]);
    assert_eq!(
        found(&host, "grida"),
        ["/shared/new.grida", "/shared/old.grida"]
    );
    change(
        &host,
        vec![moved("/shared/old.grida", "/shared/moved.grida")],
    );
    assert_eq!(
        found(&host, "grida"),
        ["/shared/new.grida", "/shared/moved.grida"]
    );
}

#[test]
fn an_extension_with_a_dot_or_a_slash_or_none_is_refused() {
    let host = host();
    for extension in ["", "tar.gz", "a/b"] {
        let query = Query::FindByExtension {
            extension: extension.into(),
            page: PageRequest::default(),
        };
        let refusal = ask(&host, query).unwrap_err();
        assert_eq!(refusal.code, code::INVALID_INPUT, "{extension:?}");
    }
}

#[test]
fn an_empty_filesystem_finds_nothing() {
    let host = host();
    assert!(found(&host, "grida").is_empty());
}

#[test]
fn removing_moving_linking_and_writing_over_a_path_keep_the_index_to_the_head() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/gone/a.grida", "a"),
        put(&host, "/shared/folder/b.grida", "b"),
        put(&host, "/shared/folder/inner/c.grida", "c"),
        put(&host, "/shared/renamed.grida", "r"),
        put(&host, "/shared/linked.grida", "l"),
        put(&host, "/shared/over/d.grida", "d"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    change(
        &host,
        vec![Change::Remove {
            path: "/shared/gone".into(),
        }],
    );
    change(&host, vec![moved("/shared/folder", "/shared/kept")]);
    change(
        &host,
        vec![moved("/shared/renamed.grida", "/shared/renamed.md")],
    );
    let link = Change::Symlink {
        path: "/shared/linked.grida".into(),
        target: "/shared/renamed.md".into(),
    };
    change(&host, vec![link]);
    change(&host, vec![put(&host, "/shared/over", "a file now")]);
    assert_eq!(
        found(&host, "grida"),
        ["/shared/kept/b.grida", "/shared/kept/inner/c.grida"]
    );
    assert_eq!(found(&host, "md"), ["/shared/renamed.md"]);
}

#[test]
fn the_walk_indexes_the_files_committed_before_the_index_by_when_each_was_created() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/x/old.grida", "o")]).unwrap();
    change(
        &host,
        vec![
            put(&host, "/y/new.grida", "n"),
            put(&host, "/y/z/notes.md", "m"),
        ],
    );
    change(&host, vec![put(&host, "/x/old.grida", "rewritten")]);
    forget_the_index(&host);
    refused(&host, "grida");
    while step(&host) {
        refused(&host, "grida");
    }
    assert_eq!(found(&host, "grida"), ["/y/new.grida", "/x/old.grida"]);
    assert_eq!(found(&host, "md"), ["/y/z/notes.md"]);
    assert!(!step(&host), "a done walk books nothing");
}

#[test]
fn a_move_behind_the_walk_takes_it_back_so_nothing_moved_there_is_missed() {
    let host = host();
    let changes = vec![
        put(&host, "/a/k.md", "k"),
        put(&host, "/m/n.md", "n"),
        put(&host, "/z/q/far.grida", "far"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    forget_the_index(&host);
    for _ in ["/a", "/a/k.md", "/m"] {
        assert!(step(&host));
    }
    change(&host, vec![moved("/z/q", "/a/q")]);
    walk(&host);
    assert_eq!(found(&host, "grida"), ["/a/q/far.grida"]);
}

#[test]
fn writing_over_a_file_the_walk_has_not_reached_keeps_when_it_was_created() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/x/old.grida", "o")]).unwrap();
    change(&host, vec![put(&host, "/y/new.grida", "n")]);
    forget_the_index(&host);
    change(&host, vec![put(&host, "/x/old.grida", "rewritten")]);
    walk(&host);
    assert_eq!(found(&host, "grida"), ["/y/new.grida", "/x/old.grida"]);
}

#[test]
fn a_file_moved_to_gain_an_extension_is_found() {
    let host = host();
    let changes = vec![
        put(&host, "/s/a.grida", "a"),
        put(&host, "/s/d", "d"),
        put(&host, "/s/e", "e"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    forget_the_index(&host);
    change(&host, vec![moved("/s/e", "/s/e.grida")]);
    walk(&host);
    change(&host, vec![put(&host, "/s/b.grida", "b")]);
    change(&host, vec![moved("/s/d", "/s/d.grida")]);
    assert_eq!(
        found(&host, "grida"),
        ["/s/b.grida", "/s/e.grida", "/s/a.grida", "/s/d.grida"]
    );
}

#[test]
fn an_upgrade_indexes_the_files_an_earlier_build_did_not() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/x/old.grida", "o")]).unwrap();
    change(&host, vec![put(&host, "/y/new.grida", "n")]);
    forget_the_index(&host);
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    assert_eq!(found(&host, "grida"), ["/y/new.grida", "/x/old.grida"]);
}

#[test]
fn a_file_a_rename_gives_an_extension_keeps_when_it_was_created() {
    let host = host();
    moves::founded(&host.exec(ada()), crate::upgrade::MOVES);
    let first = vec![put(&host, "/x/a.md", "a"), put(&host, "/x/plain", "p")];
    commit(&host, ada(), None, first).unwrap();
    change(&host, vec![put(&host, "/x/b.md", "b")]);
    change(&host, vec![moved("/x/plain", "/x/plain.md")]);
    assert_eq!(found(&host, "md"), ["/x/b.md", "/x/a.md", "/x/plain.md"]);
}

fn dates(host: &MockHost) -> BTreeMap<String, u64> {
    let ctx = host.exec(ada());
    let places = crate::places::Places::of(&ctx);
    let rows = EXTENSION_OF.all(&ctx).unwrap();
    rows.into_iter()
        .filter(|(_, row)| !row.extension.is_empty())
        .map(|(kept, row)| (places.path_of(&kept).unwrap().unwrap(), row.created))
        .collect()
}

fn committed(host: &MockHost, changes: Vec<Change>) -> u64 {
    change(host, changes);
    COUNT.get(&host.exec(ada())).unwrap().unwrap()
}

#[test]
fn a_run_of_the_walk_brings_a_bounded_number_of_files_however_many_a_folder_or_a_commit_holds() {
    let host = host();
    let many = 2 * ENTRIES_A_RUN + 1;
    let tree = (0..many).map(|n| put(&host, &format!("/shared/a/{}/{n}.md", n % 2), "t"));
    commit(&host, ada(), None, tree.collect()).unwrap();
    let beside = committed(&host, vec![put(&host, "/shared/b-side.md", "s")]);
    let whole_tree = committed(&host, vec![moved("/shared/a", "/shared/b")]);
    let one_by_one = (0..many).map(|n| put(&host, &format!("/x/{n}.md"), "o"));
    let one_by_one = committed(&host, one_by_one.collect());
    let gone = Change::Remove {
        path: "/x/7.md".into(),
    };
    change(&host, vec![gone]);
    super::swept(&host);
    forget_the_index(&host);
    let mut before = dates(&host);
    let its_row_and_a_row_a_word = 3;
    loop {
        let dates_commits = matches!(
            EXTENSION_WALK.get(&host.exec(ada())).unwrap(),
            Some(ExtensionWalk::History { .. })
        );
        let most = match dates_commits {
            true => ENTRIES_A_RUN,
            false => ROWS_A_RUN.div_ceil(its_row_and_a_row_a_word),
        };
        let goes_on = crate::extensions::index_page(&host.exec(ada()), ROWS_A_RUN).unwrap();
        let now = dates(&host);
        let brought = now
            .iter()
            .filter(|(path, date)| before.get(*path) != Some(date));
        let brought = brought.count() as u64;
        assert!(brought <= most, "{brought} files in one run");
        before = now;
        if !goes_on {
            break;
        }
    }
    let tree = (0..many).map(|n| (format!("/shared/b/{}/{n}.md", n % 2), whole_tree));
    let singles = (0..many)
        .filter(|n| *n != 7)
        .map(|n| (format!("/x/{n}.md"), one_by_one));
    let side = ("/shared/b-side.md".to_owned(), beside);
    assert_eq!(before, tree.chain(singles).chain([side]).collect());
    assert!(DATED_TO.get(&host.exec(ada())).unwrap().is_none());
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    assert_eq!(dates(&host), before);
}
