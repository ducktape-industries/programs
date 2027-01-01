//! Finding by any part of a name: what is found and in which order, the index kept to the head by
//! every change and filled by a walk whatever moves meanwhile, and what a search costs.
use super::*;
use crate::folder::Read;
use crate::now::Tree;
use crate::objects::{At, Folders};
use crate::sight::{Asked, Sight};
use crate::state::{
    EXTENSION_OF, HEAD, NAMED, NAMED_BY_PATH, NAMED_BY_PATH_WHOLE, NAMES_WALK, NamesWalk,
    WITHIN_A_WORD,
};

fn asked(host: &MockHost, text: &str, under: &str, page: PageRequest) -> PageRows<EntryRow> {
    let query = Query::FindByName {
        text: text.into(),
        under: under.into(),
        page,
    };
    let Reply::Rows(rows) = ask(host, query).unwrap() else {
        panic!("not rows")
    };
    rows
}

pub(super) fn pages(host: &MockHost, text: &str, under: &str, limit: u64) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let rows = asked(host, text, under, PageRequest::resume(after, limit));
        pages.push(rows.items.into_iter().map(|entry| entry.path).collect());
        after = rows.next;
        if after.is_none() {
            return pages;
        }
    }
}

fn found(host: &MockHost, text: &str) -> Vec<String> {
    pages(host, text, "/", 100).concat()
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

fn removed(path: &str) -> Change {
    Change::Remove { path: path.into() }
}

fn made(path: &str) -> Change {
    Change::Mkdir { path: path.into() }
}

fn linked(path: &str, target: &str) -> Change {
    Change::Symlink {
        path: path.into(),
        target: target.into(),
    }
}

type Index = (Vec<(String, u32, u64, String)>, Vec<(String, String)>);

fn index(host: &MockHost) -> Index {
    let ctx = host.exec(ada());
    let named = NAMED.all(&ctx).unwrap();
    let undated = |(word, _, _, kept): &(String, u32, u64, String)| {
        let row = EXTENSION_OF.get(&ctx, kept).unwrap().unwrap();
        let at = crate::places::named_at(kept, &row);
        (word.clone(), crate::names::depth(&at), at)
    };
    let mut by_path: Vec<_> = named.iter().map(undated).collect();
    by_path.sort();
    assert_eq!(
        NAMED_BY_PATH.all(&ctx).unwrap(),
        by_path,
        "both orders hold the same"
    );
    (named, WITHIN_A_WORD.all(&ctx).unwrap())
}

pub(super) fn forget_the_names(host: &MockHost) {
    let ctx = host.exec(ada());
    let (named, within) = index(host);
    named.iter().for_each(|row| NAMED.remove(&ctx, row));
    let by_path = NAMED_BY_PATH.all(&ctx).unwrap();
    (by_path.iter()).for_each(|row| NAMED_BY_PATH.remove(&ctx, row));
    (within.iter()).for_each(|row| WITHIN_A_WORD.remove(&ctx, row));
    NAMES_WALK.remove(&ctx);
}

fn step(host: &MockHost) -> bool {
    crate::names::index_page(&host.exec(ada())).unwrap()
}

fn is_the_index_a_walk_makes(host: &MockHost) {
    swept(host);
    let kept = index(host);
    forget_the_names(host);
    while step(host) {}
    assert_eq!(kept, index(host));
}

#[test]
fn any_part_of_a_name_finds_a_file_a_folder_or_a_link_in_either_case() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/shots/Screenshot 20261226.PNG", "s"),
        put(&host, "/shared/shots/가족사진첩.jpg", "p"),
        put(&host, "/shared/notes/chat_send-v2.md", "c"),
        put(&host, "/shared/box/photo17.png", "o"),
        linked("/shared/notes/latest", "/shared/shots"),
        made("/shared/iPhone"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let screenshot = ["/shared/shots/Screenshot 20261226.PNG"];
    for text in ["shot 2026", "SCREEN", "eensho", "1226", ".png", "2026 sc"] {
        let last = found(&host, text).pop();
        assert_eq!(last.as_deref(), Some(screenshot[0]), "{text}");
    }
    assert_eq!(found(&host, "shot"), ["/shared/shots", screenshot[0]]);
    for text in ["사진", "사진첩", "족사", "첩", "가족 jpg"] {
        assert_eq!(
            found(&host, text),
            ["/shared/shots/가족사진첩.jpg"],
            "{text}"
        );
    }
    assert_eq!(found(&host, "t_send"), ["/shared/notes/chat_send-v2.md"]);
    assert_eq!(found(&host, "phone"), ["/shared/iPhone"]);
    assert_eq!(found(&host, "7"), ["/shared/box/photo17.png"]);
    assert_eq!(found(&host, "x"), ["/shared/box"]);
    assert_eq!(found(&host, "test"), ["/shared/notes/latest"]);
    for text in ["shots 2026", "nowhere", "shared/shots", "-", "p x"] {
        assert!(found(&host, text).is_empty(), "{text}");
    }
    let blank = Query::FindByName {
        text: "  ".into(),
        under: "/".into(),
        page: PageRequest::default(),
    };
    assert_eq!(ask(&host, blank).unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn an_id_is_found_by_how_it_begins() {
    let host = host();
    let id = "18df9127f1a3eef4c0b1";
    let changes = vec![put(&host, &format!("/shared/{id}.md"), "i")];
    commit(&host, ada(), None, changes).unwrap();
    assert_eq!(found(&host, "18df91"), [format!("/shared/{id}.md")]);
    assert!(found(&host, "f1a3").is_empty());
}

#[test]
fn starts_come_first_then_the_nearest_the_top_and_the_newest_each_once_on_pages_of_any_size() {
    let host = host();
    let first = vec![
        put(&host, "/shared/deep/er/design.md", "old"),
        put(&host, "/shared/redesign.md", "within"),
        put(&host, "/shared/deep/design-designs.md", "two words"),
    ];
    commit(&host, ada(), None, first).unwrap();
    change(&host, vec![put(&host, "/shared/deep/zz design.md", "new")]);
    change(&host, vec![made("/shared/design")]);
    let all = [
        "/shared/design",
        "/shared/deep/zz design.md",
        "/shared/deep/design-designs.md",
        "/shared/deep/er/design.md",
        "/shared/redesign.md",
    ];
    for limit in [1, 2, 3, 100] {
        assert_eq!(pages(&host, "design", "/", limit).concat(), all, "{limit}");
    }
    assert_eq!(pages(&host, "design", "/", 5).len(), 1);
}

#[test]
fn many_words_that_hold_what_was_typed_are_walked_a_few_at_a_time_and_miss_none() {
    let host = host();
    let many: Vec<Change> = (0..70)
        .map(|n| {
            let name = match n % 2 {
                0 => format!("shot{n}.png"),
                _ => format!("snapshot{n}.png"),
            };
            put(&host, &format!("/shared/{name}"), "s")
        })
        .collect();
    commit(&host, ada(), None, many).unwrap();
    for limit in [7, 100] {
        let mut names = pages(&host, "shot", "/", limit).concat();
        assert!(
            names[..35]
                .iter()
                .all(|name| name.starts_with("/shared/shot"))
        );
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 70);
    }
}

#[test]
fn a_search_under_a_folder_finds_what_lies_below_it_however_deep_and_through_a_link() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/a/log.md", "1"),
        put(&host, "/shared/a/b/c/log.md", "2"),
        put(&host, "/shared/ab/log.md", "3"),
        linked("/shared/to-a", "a"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let below = ["/shared/a/log.md", "/shared/a/b/c/log.md"];
    assert_eq!(pages(&host, "log", "/shared/a", 100), [below]);
    assert_eq!(pages(&host, "log", "/shared/to-a", 100), [below]);
    assert!(pages(&host, "a", "/shared/a", 100).concat().is_empty());
    let nowhere = Query::FindByName {
        text: "log".into(),
        under: "/shared/none".into(),
        page: PageRequest::default(),
    };
    assert_eq!(ask(&host, nowhere).unwrap_err().code, code::NOT_FOUND);
}

#[test]
fn a_search_under_a_folder_answers_the_nearest_first_and_then_by_path_on_pages_of_any_size() {
    let host = host();
    let paths = [
        "/shared/a/b/z/log.md",
        "/shared/a/b/log-2.md",
        "/shared/a/b/log",
        "/shared/a/b/c/logbook.md",
        "/shared/a/b/c/changelog.md",
        "/shared/a/b-c/log",
        "/shared/a/b0/log",
        "/shared/a/a/log",
        "/shared/a/log",
        "/shared/log",
        "/shared/z/z/z/log",
    ];
    for path in paths {
        commit(&host, ada(), head(&host), vec![put(&host, path, path)]).unwrap();
    }
    let below = [
        "/shared/a/b/log",
        "/shared/a/b/log-2.md",
        "/shared/a/b/c/logbook.md",
        "/shared/a/b/z/log.md",
        "/shared/a/b/c/changelog.md",
    ];
    for limit in [1, 2, 3, 100] {
        assert_eq!(
            pages(&host, "log", "/shared/a/b", limit).concat(),
            below,
            "{limit}"
        );
    }
}

#[test]
fn a_search_under_a_folder_goes_on_past_any_depth_reached_elsewhere() {
    let as_deep_as_a_commit_writes = || {
        let host = host();
        let log = |folder: &str, depth: usize| {
            let above = folder.matches('/').count() + 1;
            format!("{folder}{}/log", "/d".repeat(depth - above))
        };
        let elsewhere = [255, 256].map(|depth| log("/shared/z", depth));
        let here = [256, 257, 300].map(|depth| log("/shared/k", depth));
        let changes = elsewhere.iter().chain(&here).map(|at| put(&host, at, "l"));
        commit(&host, ada(), None, changes.collect()).unwrap();
        for limit in [1, 50] {
            assert_eq!(pages(&host, "log", "/shared/k", limit).concat(), here);
        }
    };
    let on_a_stack_for_it = std::thread::Builder::new().stack_size(64 << 20);
    let ran = on_a_stack_for_it.spawn(as_deep_as_a_commit_writes).unwrap();
    ran.join().unwrap();
}

#[test]
fn an_empty_filesystem_finds_nothing() {
    assert!(found(&host(), "design").is_empty());
}

#[test]
fn every_change_keeps_the_index_to_the_head() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/gone/apple.md", "a"),
        put(&host, "/shared/folder/pear", "b"),
        put(&host, "/shared/folder/inner/plum.md", "c"),
        put(&host, "/shared/over", "d"),
        put(&host, "/shared/tree/leaf.md", "e"),
        linked("/shared/link", "/shared/over"),
        linked("/shared/other-link", "/shared/over"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    is_the_index_a_walk_makes(&host);
    let steps = [
        vec![removed("/shared/gone")],
        vec![moved("/shared/folder", "/shared/made/on/the/way")],
        vec![put(&host, "/shared/over", "rewritten")],
        vec![linked("/shared/over", "/shared/tree")],
        vec![put(&host, "/shared/tree", "a file now")],
        vec![
            removed("/shared/link"),
            moved("/shared/other-link", "/shared/renamed"),
        ],
        vec![put(&host, "/shared/renamed", "a file now")],
    ];
    for changes in steps {
        change(&host, changes);
        is_the_index_a_walk_makes(&host);
    }
    for gone in ["apple", "leaf", "folder", "link", "other"] {
        assert!(found(&host, gone).is_empty(), "{gone}");
    }
    assert_eq!(
        found(&host, "plu"),
        ["/shared/made/on/the/way/inner/plum.md"]
    );
    assert_eq!(found(&host, "way"), ["/shared/made/on/the/way"]);
    assert_eq!(found(&host, "renamed"), ["/shared/renamed"]);
    let rest = ["made", "over", "renamed", "tree"].map(|name| removed(&format!("/shared/{name}")));
    change(&host, rest.into());
    let (named, _) = index(&host);
    assert_eq!(named.len(), 1, "/shared alone: {named:?}");
    is_the_index_a_walk_makes(&host);
}

#[test]
fn putting_over_a_file_writes_none_of_its_words_again() {
    let host = host();
    commit(&host, ada(), None, vec![put(&host, "/shared/a.md", "a")]).unwrap();
    let before = index(&host);
    change(&host, vec![put(&host, "/shared/b.md", "b")]);
    change(&host, vec![put(&host, "/shared/a.md", "again")]);
    let ctx = host.exec(ada());
    let kept = (before.0.iter()).all(|row| NAMED.has(&ctx, row));
    assert!(kept, "the date a file was made stays with it");
}

fn filled(host: &MockHost, folder: &str, files: usize) -> Vec<Change> {
    (0..files)
        .map(|n| put(host, &format!("{folder}/{n}/note{n}.md"), "n"))
        .collect()
}

#[test]
fn the_walk_brings_older_names_a_bounded_page_a_run_and_a_search_waits_for_its_end() {
    let host = host();
    let changes = filled(&host, "/shared/many", 300);
    commit(&host, ada(), None, changes).unwrap();
    let kept = index(&host);
    forget_the_names(&host);
    let search = || Query::FindByName {
        text: "note".into(),
        under: "/".into(),
        page: PageRequest::default(),
    };
    let mut rows = 0;
    loop {
        assert_eq!(ask(&host, search()).unwrap_err().code, code::WRONG_STATE);
        let goes_on = step(&host);
        let (named, within) = index(&host);
        let brought = named.len() + within.len() - rows;
        assert!(brought as u64 <= crate::tour::ROWS_A_RUN + 50, "{brought}");
        rows += brought;
        if !goes_on {
            break;
        }
    }
    assert_eq!(kept, index(&host));
    assert_eq!(found(&host, "note").len(), 300);
    assert!(!step(&host), "a done walk books nothing");
}

#[test]
fn an_upgrade_names_what_an_earlier_build_did_not() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/shots/a.png", "a"),
        put(&host, "/shared/plain", "p"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    forget_the_names(&host);
    let ctx = host.exec(ada());
    for (path, row) in EXTENSION_OF.all(&ctx).unwrap() {
        if row.extension.is_empty() {
            EXTENSION_OF.remove(&ctx, &path);
        }
    }
    change(&host, vec![put(&host, "/shared/plain", "rewritten")]);
    moves::walked(|| host.exec(ada()), crate::upgrade::MOVES);
    assert_eq!(found(&host, "shots"), ["/shared/shots"]);
    assert_eq!(found(&host, "plain"), ["/shared/plain"]);
    let indexed = EXTENSION_OF.all(&host.exec(ada())).unwrap().len();
    assert_eq!(indexed, 4, "/shared, its folder and the two files");
}

#[test]
fn a_search_under_a_folder_waits_for_the_names_by_path_and_one_of_everything_does_not() {
    let host = host();
    commit(&host, ada(), None, filled(&host, "/shared/many", 600)).unwrap();
    change(&host, vec![put(&host, "/shared/few/note.md", "n")]);
    let ctx = host.exec(ada());
    let by_path = NAMED_BY_PATH.all(&ctx).unwrap();
    (by_path.iter()).for_each(|row| NAMED_BY_PATH.remove(&ctx, row));
    NAMED_BY_PATH_WHOLE.remove(&ctx);
    let under = |folder: &str| Query::FindByName {
        text: "note".into(),
        under: folder.into(),
        page: PageRequest::default(),
    };
    let mut after = None;
    let mut runs = 0;
    loop {
        let refused = ask(&host, under("/shared/few")).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(ask(&host, under("/")).is_ok());
        after = crate::names::by_path_page(&host.exec(ada()), after).unwrap();
        runs += 1;
        if runs == 1 {
            let changes = vec![
                moved("/shared/many/0", "/shared/zoo"),
                moved("/shared/many/599", "/shared/aim"),
                removed("/shared/many/1"),
                put(&host, "/shared/few/another note.md", "a"),
            ];
            change(&host, changes);
        }
        if after.is_none() {
            break;
        }
    }
    assert!(runs > 2, "a page a run");
    index(&host);
    let found = pages(&host, "note", "/shared/few", 100).concat();
    assert_eq!(
        found,
        ["/shared/few/another note.md", "/shared/few/note.md"]
    );
}

#[test]
fn a_folder_moved_while_the_walk_goes_on_loses_none_of_its_names() {
    for (from, to) in [
        ("/shared/z", "/shared/a"),
        ("/shared/m", "/shared/a"),
        ("/shared/b", "/shared/y"),
        ("/shared/m", "/shared/z2"),
    ] {
        let host = host();
        for folder in ["/shared/b", "/shared/m", "/shared/z"] {
            commit(&host, ada(), head(&host), filled(&host, folder, 120)).unwrap();
        }
        forget_the_names(&host);
        let middle = segments_of("/shared/m/50");
        loop {
            assert!(step(&host));
            let walk = NAMES_WALK.get(&host.exec(ada())).unwrap();
            if matches!(walk, Some(NamesWalk::Past(past)) if past > middle) {
                break;
            }
        }
        change(&host, vec![moved(from, to)]);
        while step(&host) {}
        swept(&host);
        let kept = index(&host);
        is_the_index_a_walk_makes(&host);
        assert_eq!(kept, index(&host), "{from} to {to}");
        assert_eq!(found(&host, "note").len(), 360, "{from} to {to}");
    }
}

fn segments_of(path: &str) -> Vec<String> {
    crate::paths::segments(path).unwrap()
}

#[test]
fn a_search_costs_what_it_finds_however_many_files_there_are() {
    let work_of = |others: usize| {
        let host = host();
        let mut changes = filled(&host, "/shared/many", others);
        changes.push(put(&host, "/shared/shots/Screenshot.png", "s"));
        commit(&host, ada(), None, changes).unwrap();
        host.borrow_mut().work = Default::default();
        let rows = asked(&host, "reensho", "/", PageRequest::first(50));
        assert_eq!(rows.items.len(), 1);
        host.borrow().work.scanned
    };
    assert_eq!(work_of(5), work_of(200));
}

#[test]
fn a_file_is_found_by_its_name_as_a_link_beside_the_folder_it_is_in() {
    let host = host();
    let changes = vec![
        put(&host, "/shared/shots/home page.png", "a"),
        put(&host, "/shared/notes.md", "b"),
        made("/shots"),
    ];
    change(&host, changes);
    let links = |text: &str| {
        let asked = Query::LinksFound(store::found::LinksFound {
            text: text.into(),
            page: PageRequest::first(20),
        });
        let Reply::LinksFound(page) = ask(&host, asked).unwrap() else {
            panic!("not links")
        };
        let links = page.items.iter().filter_map(abi::open::Open::read);
        let shown = links.map(|link| (link.address, link.name, link.beside));
        shown.collect::<Vec<_>>()
    };
    let row = |steps: &[&str], beside: &str| {
        let address = ducklink::path(PROGRAM, steps).unwrap();
        (
            address,
            (*steps.last().unwrap()).to_owned(),
            beside.to_owned(),
        )
    };
    let shots = [row(&["shots"], "/"), row(&["shared", "shots"], "/shared")];
    assert_eq!(links(" shot "), shots);
    let page = row(&["shared", "shots", "home page.png"], "/shared/shots");
    assert_eq!(links("age.p"), [page]);
    assert!(links("->").is_empty(), "no word is no refusal");
}

#[test]
fn a_search_under_a_folder_costs_the_same_however_many_bear_the_name_elsewhere() {
    let work_of = |others: usize| {
        let host = host();
        let mut changes = vec![
            put(&host, "/shared/k/runs/1/log", "l"),
            put(&host, "/shared/k/logs.md", "l"),
        ];
        for folder in ["/shared/a", "/shared/a/runs", "/shared/z", "/shared/z/runs"] {
            let logs = (0..others).map(|n| put(&host, &format!("{folder}/{n}/log"), "l"));
            changes.extend(logs);
        }
        commit(&host, ada(), None, changes).unwrap();
        host.borrow_mut().work = Default::default();
        let rows = asked(&host, "log", "/shared/k", PageRequest::first(50));
        assert_eq!(rows.items.len(), 2);
        assert!(rows.next.is_none());
        host.borrow().work.scanned
    };
    assert_eq!(work_of(2), work_of(60));
}

#[test]
fn what_a_search_opens_to_show_an_entry_is_counted_once_and_page_by_page() {
    let host = host();
    let wide = |n: usize| format!("/shared/wide/{n:03} {}", "w".repeat(60));
    let mut changes: Vec<_> = (0..700).map(|n| put(&host, &wide(n), "w")).collect();
    changes.push(put(&host, "/shared/deep/a/b/log", "l"));
    commit(&host, ada(), None, changes).unwrap();
    let ctx = host.query(ada());
    let before_the_rows = Tree::Of(HEAD.get(&ctx).unwrap().unwrap().root, At::Head);
    let (folders, sight) = (Folders::of(&ctx), Sight::of(&ctx));
    let opened_for = |path: &str| {
        let at = segments_of(path);
        assert!(!sight.hides(&at).unwrap());
        assert!(before_the_rows.node(&folders, &at).unwrap().is_some());
        let Asked { paths, policies } = sight.newly_asked();
        assert_eq!(policies, 0, "nothing here is sealed");
        (paths, folders.newly_read())
    };

    let five_folders = Read {
        pages: 5,
        entries: 6,
    };
    assert_eq!(opened_for("/shared/deep/a/b/log"), (5, five_folders));
    assert_eq!(opened_for("/shared/deep/a/b/log"), (0, Read::default()));

    let (asked, its_index_and_a_page) = opened_for(&wide(0));
    assert_eq!((asked, its_index_and_a_page.pages), (2, 2));
    assert!(its_index_and_a_page.entries > 2);
    assert_eq!(opened_for(&wide(1)), (1, Read::default()));
    let (asked, a_page_more) = opened_for(&wide(699));
    assert_eq!((asked, a_page_more.pages), (1, 1));
}

fn notes(folder: &str, many: usize) -> Vec<String> {
    (0..many)
        .map(|n| format!("{folder}/note{n:03}.md"))
        .collect()
}

fn noted(host: &MockHost, folder: &str, many: usize) {
    let notes = notes(folder, many);
    change(host, notes.iter().map(|at| put(host, at, "n")).collect());
}

#[test]
fn a_search_that_goes_on_while_rows_follow_a_folder_loses_and_repeats_nothing() {
    for under in ["/", "/shared/new"] {
        let host = host();
        noted(&host, "/shared/old", 300);
        change(&host, vec![moved("/shared/old", "/shared/new")]);
        let mut paths = Vec::new();
        let mut after = None;
        loop {
            let page = asked(&host, "note", under, PageRequest::resume(after, 17));
            paths.extend(page.items.into_iter().map(|row| row.path));
            after = page.next;
            if after.is_none() {
                break;
            }
            host.attempt(|| Files::execute(&host.exec(ada()), Op::SweepRemoved))
                .unwrap();
            host.take_output();
        }
        paths.sort();
        assert_eq!(paths, notes("/shared/new", 300));
        is_the_index_a_walk_makes(&host);
    }
}

#[test]
fn a_folder_moved_deeper_is_found_at_once_and_stands_by_its_new_depth_once_its_rows_followed() {
    let host = host();
    noted(&host, "/shared/old", 300);
    noted(&host, "/shared/less/deep", 1);
    change(&host, vec![moved("/shared/old", "/shared/far/down/below")]);
    let mut all = notes("/shared/far/down/below", 300);
    all.push("/shared/less/deep/note000.md".to_owned());
    let mut at_once = found(&host, "note");
    at_once.sort();
    assert_eq!(at_once, all);
    swept(&host);
    all.rotate_right(1);
    assert_eq!(pages(&host, "note", "/", 400).concat(), all);
    assert_eq!(pages(&host, "note", "/shared", 400).concat(), all);
    is_the_index_a_walk_makes(&host);
}

#[test]
fn a_search_by_path_that_a_moved_folder_came_into_is_refused_and_can_begin_again() {
    let host = host();
    noted(&host, "/shared/a/b", 300);
    let first = asked(&host, "note", "/shared/a", PageRequest::first(17));
    assert!(first.next.is_some());
    change(&host, vec![moved("/shared/a/b", "/shared/a/c")]);
    let goes_on = Query::FindByName {
        text: "note".into(),
        under: "/shared/a".into(),
        page: PageRequest::resume(first.next, 17),
    };
    assert_eq!(ask(&host, goes_on).unwrap_err().code, code::WRONG_STATE);
    let mut again = pages(&host, "note", "/shared/a", 17).concat();
    again.sort();
    assert_eq!(again, notes("/shared/a/c", 300));
}
