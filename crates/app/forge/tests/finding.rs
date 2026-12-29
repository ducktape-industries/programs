//! What a search over every program finds in forge: repositories and changes by their names, and files
//! by a line of their text.
use crate::common;
use common::story::*;
use common::*;
use store::found::{FoundLink, Inside, LinksFound, LinksInside};

fn found(sandbox: &MemorySandbox, text: &str) -> Vec<FoundLink> {
    let asked = Query::LinksFound(LinksFound {
        text: text.to_owned(),
        page: PageRequest::first(8),
    });
    let Reply::LinksFound(page) = abi::decode(&ask(sandbox, &asked).unwrap()).unwrap() else {
        panic!("LinksFound answers links")
    };
    assert_eq!(page.next, None);
    let links = page.items.iter();
    links.map(|link| link.read().unwrap()).collect()
}

fn named(sandbox: &MemorySandbox, text: &str) -> Vec<(String, String)> {
    let links = found(sandbox, text).into_iter();
    links.map(|link| (link.name, link.beside)).collect()
}

fn of(name: &str, beside: &str) -> (String, String) {
    (name.to_owned(), beside.to_owned())
}

fn inside(sandbox: &MemorySandbox, texts: &[&str]) -> Inside {
    let asked = Query::LinksInside(LinksInside {
        texts: texts.iter().map(|text| (*text).to_owned()).collect(),
        limit: 8,
    });
    let Reply::LinksInside(inside) = abi::decode(&ask(sandbox, &asked).unwrap()).unwrap() else {
        panic!("LinksInside answers what it read")
    };
    inside
}

fn lines(inside: &Inside, text: usize) -> Vec<FoundLink> {
    let links = inside.found[text].links.iter();
    links.map(|link| link.read().unwrap()).collect()
}

fn address(tail: &[&str]) -> String {
    ducklink::path(forge::PROGRAM, tail).unwrap()
}

#[test]
fn a_repository_and_a_change_are_found_by_the_words_of_their_names() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Opening hours of the project"))
        .unwrap();
    let sandbox = &rig.sandbox;
    let repository = of(REPO, "Repository");
    let change = of(
        "#1 · Opening hours of the project",
        "Change in project · Open",
    );
    assert_eq!(named(sandbox, "proj"), [repository, change.clone()]);
    assert_eq!(named(sandbox, "open hours"), []);
    for text in ["hours opening", "#1", "OPENING ho"] {
        assert_eq!(
            named(sandbox, text),
            std::slice::from_ref(&change),
            "{text}"
        );
    }
    let [link] = found(sandbox, "hours").try_into().unwrap();
    assert_eq!(link.address, address(&[REPO, "change", "1"]));

    rig.execute(&Op::ChangeEdit {
        repo: REPO.into(),
        n: 1,
        title: Some("Closing days".into()),
        body: None,
        reviewers: None,
    })
    .unwrap();
    assert_eq!(named(&rig.sandbox, "hours"), []);
    let renamed = of("#1 · Closing days", "Change in project · Open");
    assert_eq!(named(&rig.sandbox, "days"), [renamed]);
}

#[test]
fn an_archived_repository_is_found_and_said_to_be_one() {
    let sandbox = founded();
    create(&sandbox, "bakery-site", HashKind::Sha1);
    act(
        &sandbox,
        OWNER,
        &Op::Archive {
            repo: "bakery-site".into(),
            archived: true,
        },
    )
    .unwrap();
    assert_eq!(
        named(&sandbox, "bakery"),
        [of("bakery-site", "Repository · Archived")]
    );
}

#[test]
fn a_file_is_found_by_a_line_of_its_text_on_the_default_branch_alone() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    let read = inside(&rig.sandbox, &["Project", "keep old", "old", "added"]);
    assert_eq!(read.unread, None);
    let [readme] = lines(&read, 0).try_into().unwrap();
    let blob = |path: &[&str]| address(&[&[REPO, "blob", story.root.as_str()], path].concat());
    assert_eq!(readme.address, blob(&["README.md", "L1"]));
    assert_eq!(readme.beside, "project · README.md");
    let [old] = lines(&read, 2).try_into().unwrap();
    assert_eq!(old.address, blob(&["src", "lib.rs", "L3"]));
    assert_eq!(old.name, "old");
    for not_there in [1, 3] {
        assert_eq!(lines(&read, not_there), []);
    }
}

#[test]
fn a_repository_that_holds_more_text_than_is_read_is_named_and_the_others_are_read() {
    let sandbox = founded();
    let zero = Hash::Sha1.zero();
    let long = "a line of the shop\n".repeat(40_000);
    let shop: &[(&str, &[u8])] = &[("notice.md", b"The shop is open\n")];
    let log: &[(&str, &[u8])] = &[("a.log", long.as_bytes()), ("b.log", long.as_bytes())];
    for (repo, files) in [("shop", shop), ("log", log), ("empty", &[])] {
        create(&sandbox, repo, HashKind::Sha1);
        let mut store = MemoryObjects::new(Hash::Sha1);
        let head = file_commit(&mut store, &[], 1, files);
        let pack = pack_of(&store, &all_ids(&store));
        let to = "refs/heads/main";
        push(&sandbox, OWNER, repo, &[(zero, head, to)], &pack).unwrap();
    }
    let read = inside(&sandbox, &["shop"]);
    let [notice] = lines(&read, 0).try_into().unwrap();
    assert_eq!(notice.beside, "shop · notice.md");
    let unread = read.unread.unwrap();
    assert!(unread.contains("did not read log."), "{unread}");
}

#[test]
fn what_stood_before_the_index_is_found_once_an_upgrade_has_read_it() {
    let mut rig = Rig::start(bounds(), HashKind::Sha1);
    let story = Story::pushed(&mut rig);
    rig.execute(&story.open("Opening hours")).unwrap();
    let is_kept_now_alone = |key: &[u8]| key.starts_with(b"called") | key.starts_with(b"moves/");
    let mut host = rig.sandbox.forge.borrow_mut();
    host.state.retain(|key, _| !is_kept_now_alone(key));
    drop(host);
    let asked = Query::LinksFound(LinksFound {
        text: "hours".into(),
        page: PageRequest::first(8),
    });
    let refused = ask(&rig.sandbox, &asked).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    for _ in 0..20 {
        rig.execute(&Op::CarryOn).unwrap();
    }
    let change = of("#1 · Opening hours", "Change in project · Open");
    assert_eq!(named(&rig.sandbox, "hours"), [change]);
    assert_eq!(named(&rig.sandbox, "project"), [of(REPO, "Repository")]);
}
