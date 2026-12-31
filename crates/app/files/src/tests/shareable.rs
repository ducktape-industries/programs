//! One file as somebody with no account reads it by a link: its name and its bytes as they are now,
//! and none for a folder, a symlink, a path written otherwise and a file that is gone.
use ::program::implements::Called;
use identity_role::ResourceAddress;
use identity_role::mock::Roster;
use shareable_trait::{File, Part, Shown};

use super::*;

const LINK: [u8; 32] = [77; 32];
const MENU: &str = "/shared/shop/menu.pdf";

fn open(host: &MockHost, kind: &str, id: &str) {
    let place = ResourceAddress {
        program: PROGRAM.into(),
        kind: kind.into(),
        id: id.into(),
    };
    host.identity_letting(Roster::users([1, 2]), [(LINK.to_vec(), place)]);
}

fn answered(host: &MockHost, query: &shareable_trait::Query) -> shareable_trait::Reply {
    let roles = MockHost::roles();
    let unlisted = roles.iter().filter(|(role, _)| *role != abi::role::ACCESS);
    let env = Env {
        roles: unlisted
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .collect(),
        ..MockHost::env(PROGRAM).signed(LINK, None)
    };
    let asked = Called::by_anyone(shareable_trait::NAME, query);
    ::program::query::<Files>(&host.query(env), &asked).unwrap();
    abi::decode(&host.take_response()).unwrap()
}

fn shown(host: &MockHost) -> Option<Shown> {
    match answered(host, &shareable_trait::Query::Shown { after: None }) {
        shareable_trait::Reply::Shown(shown) => shown.map(|shown| shown.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn part(host: &MockHost, id: &str, offset: u64) -> Option<Part> {
    let asked = shareable_trait::Query::File {
        file: id.into(),
        offset,
    };
    match answered(host, &asked) {
        shareable_trait::Reply::File(part) => part.map(|part| part.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_holds_a_files_link_reads_its_name_and_its_bytes_as_they_are_now() {
    let host = host();
    let write = |text| commit(&host, ada(), head(&host), vec![put(&host, MENU, text)]).unwrap();
    write("soup");
    open(&host, "file", MENU);
    let menu = shown(&host).unwrap();
    let files: Vec<File> = (menu.files.iter())
        .map(|file| file.read().unwrap())
        .collect();
    assert_eq!(
        (menu.title.as_str(), menu.text.as_str(), menu.by),
        ("menu.pdf", "", None)
    );
    let [file] = files.as_slice() else {
        panic!("one file: {files:?}");
    };
    assert_eq!(
        (file.name.as_str(), file.media.as_str(), file.bytes),
        ("menu.pdf", "application/pdf", 4)
    );
    assert!(!file.id.contains("shop"), "an id names no folder");
    let soup = part(&host, &file.id, 0).unwrap();
    assert_eq!((soup.bytes.as_slice(), soup.ends), (&b"soup"[..], true));
    let rest = part(&host, &file.id, 2).unwrap();
    assert_eq!((rest.bytes.as_slice(), &rest.of), (&b"up"[..], &soup.of));
    assert_eq!(part(&host, MENU, 0), None);
    write("stew and bread");
    let stew = part(&host, &file.id, 0).unwrap();
    assert_eq!(stew.bytes, b"stew and bread");
    assert_ne!(stew.of, soup.of, "other contents go by another name");
}

#[test]
fn a_long_file_comes_to_whoever_holds_its_link_a_part_at_a_time() {
    let host = host();
    let long = put(&host, MENU, &longer_than_a_part());
    commit(&host, ada(), None, vec![long]).unwrap();
    open(&host, "file", MENU);
    let first = part(&host, "1", 0).unwrap();
    assert_eq!(
        (first.bytes.len() as u64, first.ends),
        (files_trait::PART, false)
    );
    let last = part(&host, "1", files_trait::PART).unwrap();
    assert_eq!((last.bytes.as_slice(), last.ends), (&b"end"[..], true));
}

#[test]
fn a_folder_a_symlink_a_path_written_otherwise_and_a_file_that_is_gone_are_shown_to_nobody() {
    let host = host();
    let linked = Change::Symlink {
        path: "/shared/shop/today".into(),
        target: MENU.into(),
    };
    commit(&host, ada(), None, vec![put(&host, MENU, "soup"), linked]).unwrap();
    for (kind, id) in [
        ("file", "/shared/shop"),
        ("file", "/shared/shop/today"),
        ("file", "/shared/shop/gone.pdf"),
        ("file", "/shared//shop/menu.pdf"),
        ("file", "shared/shop/menu.pdf"),
        ("file", "/"),
        ("page", MENU),
    ] {
        open(&host, kind, id);
        assert_eq!(shown(&host), None, "{kind} {id}");
        assert_eq!(part(&host, "1", 0), None, "{kind} {id}");
    }
    open(&host, "file", MENU);
    assert!(shown(&host).is_some());
    let removed = Change::Remove { path: MENU.into() };
    commit(&host, ada(), head(&host), vec![removed]).unwrap();
    assert_eq!(shown(&host), None);
}
