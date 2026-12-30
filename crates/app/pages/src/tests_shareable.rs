//! A page as somebody with no account reads it by a link: its words as Markdown that names people by
//! their names and nothing here by an address, its pictures part by part, and none once it is gone or
//! was never everyone's.
use std::collections::BTreeMap;

use ::program::implements::Called;
use ::program::{BlobId, Env, Error, MockHost, Roles, code};
use access_contract::{Readable, Reply as Told};
use files_trait::{Contents, EntryInfo, Node, Snapshot, Stood};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Kind as Whose, Profile, ResourceAddress};
use shareable_trait::{File, PART, Part, Shown};

use crate::tests_kept::{
    ORTHORY, TECH, beside_a_workspace, make, orthory_keeps_page_seven, send, told, with_workspace,
};
use crate::*;

const LINK: [u8; 32] = [77; 32];
const VAN: &str = "/shared/shop/van.jpg";
const SECRET: &str = "/shared/shop/prices.txt";
const PICTURE: [u8; 5] = [1, 2, 3, 4, 5];
const FILE: BlobId = BlobId::Sha256([9; 32]);

fn page_seven() -> ResourceAddress {
    ResourceAddress {
        program: PROGRAM.into(),
        kind: "page".into(),
        id: "7".into(),
    }
}

fn files(request: &[u8]) -> Result<Vec<u8>, Error> {
    let asked = Called::opened::<files_trait::Op, files_trait::Query>(request)
        .expect("files is asked by its trait");
    let snapshot = Snapshot::named(BlobId::Sha256([1; 32]));
    let reply = match asked {
        files_trait::Query::Stat { path, .. } => {
            let stands = [VAN, SECRET].contains(&path.as_str());
            let node = Node::File {
                file: FILE,
                size: PICTURE.len() as u64,
                exec: false,
            };
            files_trait::Reply::Stood(Stood {
                snapshot: Some(snapshot),
                entry: stands.then_some(EntryInfo {
                    path,
                    node,
                    meta: BTreeMap::new(),
                }),
            })
        }
        files_trait::Query::Read { offset, .. } => {
            let from = offset as usize;
            let to = PICTURE.len().min(from + 3);
            files_trait::Reply::Contents(Contents {
                snapshot,
                bytes: PICTURE[from..to].to_vec(),
                ends: to == PICTURE.len(),
            })
        }
        other => return Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
    };
    Ok(abi::encode(&reply))
}

fn crosspond(_: &[u8]) -> Result<Vec<u8>, Error> {
    let mut genesis = [0; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    let here = crosspond_trait::mock::home(genesis);
    Ok(abi::encode(&crosspond_trait::Reply::Here(here)))
}

fn open(host: &MockHost, place: ResourceAddress) {
    let named = |(number, name): (u64, &str)| Profile {
        number,
        name: name.into(),
        kind: Whose::User,
    };
    let people = [(ORTHORY, "Dana"), (TECH, "Tess")].map(named);
    host.identity_letting(Roster::from(people.to_vec()), [(LINK.to_vec(), place)]);
}

fn beside(keeps: impl Fn(&[u8]) -> Result<Vec<u8>, Error> + 'static) -> MockHost {
    let host = beside_a_workspace(keeps);
    let mut state = host.borrow_mut();
    let files = Box::new(|_: Env, request: &[u8]| files(request));
    let crosspond = Box::new(|_: Env, request: &[u8]| crosspond(request));
    state
        .siblings
        .insert("ducktape-industries/files".into(), files);
    state.siblings.insert("crosspond".into(), crosspond);
    drop(state);
    open(&host, page_seven());
    host
}

fn everyones_page() -> MockHost {
    let host = beside(|request| Ok(hierarchy_trait::mock::kept(request, |_| None)));
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    host
}

fn write(host: &MockHost, after: Option<BlockId>, text: &str) {
    let wrote = Op::WriteMarkdown {
        page: 7,
        parent: None,
        after,
        tag: 1,
        text: text.into(),
    };
    send(host, ORTHORY, wrote).unwrap();
}

fn shows(text: &str) -> Shown {
    let host = everyones_page();
    write(&host, None, text);
    shown(&host, None).unwrap()
}

/// The roles of a network, whose access role nobody fills unless the test keeps read lists.
fn roles(host: &MockHost) -> Roles {
    let access = MockHost::role(abi::role::ACCESS);
    let has_lists = host.borrow().siblings.contains_key(&access);
    let roles = MockHost::roles_with(abi::role::CROSSPOND, "crosspond");
    let filled = roles
        .iter()
        .filter(|(role, _)| has_lists || *role != abi::role::ACCESS);
    filled
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect()
}

fn answered(host: &MockHost, query: &shareable_trait::Query) -> shareable_trait::Reply {
    let env = Env {
        roles: roles(host),
        ..MockHost::env(PROGRAM).signed(LINK, None)
    };
    let asked = Called::by_anyone(shareable_trait::NAME, query);
    ::program::query::<Pages>(&host.query(with_workspace(env)), &asked).unwrap();
    abi::decode(&host.take_response()).unwrap()
}

fn shown(host: &MockHost, after: Option<Vec<u8>>) -> Option<Shown> {
    match answered(host, &shareable_trait::Query::Shown { after }) {
        shareable_trait::Reply::Shown(shown) => shown.map(|shown| shown.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn file(host: &MockHost, id: &str, offset: u64) -> Option<Part> {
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
fn whoever_holds_a_pages_link_reads_it_as_it_stands_now_and_who_made_it() {
    let host = everyones_page();
    write(&host, None, "Bring a mat.");
    let first = shown(&host, None).unwrap();
    assert_eq!(
        (first.title.as_str(), first.by.as_deref()),
        ("page 7", Some("Dana"))
    );
    assert_eq!(
        (first.text.as_str(), first.next, first.files.len()),
        ("Bring a mat.", None, 0)
    );
    write(&host, Some(1), "And a hat.");
    let now = shown(&host, None).unwrap();
    assert_eq!(now.text, "Bring a mat.\n\nAnd a hat.");
}

#[test]
fn people_stand_by_their_names_and_nothing_here_by_its_address() {
    for (written, read) in [
        ("Ask **<@21>**, or <@15>.", "Ask **@Tess**, or @Dana."),
        (
            "See [the prices](duck://net-725bcad1/@ducktape-industries/files/shared/shop/prices.txt) first",
            "See the prices first",
        ),
        (
            "See duck://net-725bcad1/@ducktape-industries/files/shared/shop/prices.txt first",
            "See … first",
        ),
        (
            "See [the menu](https://shop.example/menu)",
            "See [the menu](https://shop.example/menu)",
        ),
        (
            "Before\n\n<duck://net-725bcad1/@ducktape-industries/pages/9>\n\nAfter",
            "Before\n\nAfter",
        ),
        (
            "```sh\nopen duck://net-725bcad1/@ducktape-industries/pages/9 now\n```",
            "```sh\nopen … now\n```",
        ),
    ] {
        assert_eq!(shows(written).text, read, "{written}");
    }
}

#[test]
fn every_kind_of_block_reads_back_as_itself_and_a_toggle_stands_open() {
    let whole = "## Food\n\n- bread\n  - rye\n- cheese\n\n> A quote\n\n```sh\nls <a>\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n- [x] done";
    assert_eq!(shows(whole).text, whole);
    let folded = "<details>\n<summary>How to get there</summary>\n\nTake bus 7.\n\n</details>";
    assert_eq!(shows(folded).text, "**How to get there**\n\nTake bus 7.");
}

#[test]
fn a_picture_is_named_by_its_file_alone_and_comes_part_by_part() {
    let host = everyones_page();
    let link = "duck://net-725bcad1/@ducktape-industries/files/shared/shop/van.jpg";
    write(
        &host,
        None,
        &format!("![the van]({VAN})\n\n![again]({link})"),
    );
    let page = shown(&host, None).unwrap();
    let files: Vec<File> = (page.files.iter())
        .map(|file| file.read().unwrap())
        .collect();
    let ids: Vec<&str> = files.iter().map(|file| file.id.as_str()).collect();
    let drawn = format!("![the van]({})\n\n![again]({})", ids[0], ids[1]);
    assert_eq!(page.text, drawn);
    for shown in &files {
        assert_eq!(
            (shown.name.as_str(), shown.media.as_str(), shown.bytes),
            ("van.jpg", "image/jpeg", 5)
        );
        let part = |bytes: &[u8], ends| Part {
            of: abi::encode(&FILE),
            bytes: bytes.to_vec(),
            ends,
        };
        assert_eq!(file(&host, &shown.id, 0), Some(part(&[1, 2, 3], false)));
        assert_eq!(file(&host, &shown.id, 3), Some(part(&[4, 5], true)));
    }
}

#[test]
fn a_picture_is_left_out_where_a_read_list_keeps_strangers_from_files() {
    let host = everyones_page();
    write(&host, None, &format!("![the van]({VAN})\n\nA van."));
    let block = shown(&host, None).unwrap().files[0].read().unwrap().id;
    for (unread, is_shown) in [
        ("ducktape-industries/chat", true),
        ("ducktape-industries/files", false),
    ] {
        let listed = move |_: Env, _: &[u8]| {
            Ok(abi::encode(&Told::Readable(Readable {
                account: None,
                unread: vec![unread.into()],
            })))
        };
        let access = MockHost::role(abi::role::ACCESS);
        host.borrow_mut().siblings.insert(access, Box::new(listed));
        let page = shown(&host, None).unwrap();
        assert_eq!(page.files.is_empty(), !is_shown, "{unread}");
        assert_eq!(file(&host, &block, 0).is_some(), is_shown, "{unread}");
        assert!(page.text.contains("the van"), "{}", page.text);
    }
}

#[test]
fn a_file_that_is_no_picture_of_this_network_is_not_shown_and_its_words_stay() {
    let elsewhere = "duck://net-00000000/@ducktape-industries/files/shared/shop/van.jpg";
    for url in [SECRET, "/shared/shop/gone.jpg", elsewhere] {
        let host = everyones_page();
        write(&host, None, &format!("![the van]({url})\n\nA van."));
        let page = shown(&host, None).unwrap();
        assert_eq!(page.text, "the van\n\nA van.", "{url}");
        assert!(page.files.is_empty());
        for block in 0..3 {
            assert_eq!(file(&host, &block.to_string(), 0), None);
        }
    }
}

#[test]
fn a_long_page_comes_in_parts_that_read_as_one_and_never_part_a_list() {
    let host = everyones_page();
    let line = "a line of a long page ".repeat(PART / 22 / 3);
    let written = [
        format!("{line}one"),
        format!("- {line}two\n- {line}three\n- {line}four"),
        format!("{line}five"),
    ];
    for text in written.iter().rev() {
        write(&host, None, text);
    }
    let first = shown(&host, None).unwrap();
    assert_eq!(first.text, written[..2].join("\n\n"));
    let rest = shown(&host, first.next).unwrap();
    assert_eq!(
        (rest.title.as_str(), rest.text.as_str(), rest.next),
        ("page 7", written[2].as_str(), None)
    );
}

#[test]
fn a_page_that_is_gone_or_somebodys_own_or_named_otherwise_is_shown_to_nobody() {
    let host = everyones_page();
    let another_kind = ResourceAddress {
        kind: "block".into(),
        ..page_seven()
    };
    let numbered = ["+7", "07", "8", "seven"].map(|id| ResourceAddress {
        id: id.into(),
        ..page_seven()
    });
    for place in [another_kind].into_iter().chain(numbered) {
        open(&host, place.clone());
        assert_eq!(shown(&host, None), None, "{place:?}");
    }
    open(&host, page_seven());
    send(&host, ORTHORY, Op::RemovePage { page: 7 }).unwrap();
    assert_eq!(shown(&host, None), None);
    send(&host, ORTHORY, Op::BringBack { page: 7 }).unwrap();
    assert!(shown(&host, None).is_some());
    let kept = beside(orthory_keeps_page_seven);
    send(&kept, ORTHORY, make(7, Place::Shared)).unwrap();
    told(&kept, 7).unwrap();
    open(&kept, page_seven());
    assert_eq!(shown(&kept, None), None);
}
