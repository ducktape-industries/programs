//! A page as somebody with no account reads it by a link: the page as it stands and its pictures
//! while it is live and everyone's, and one refusal for whatever else the link's key opens.
use std::collections::{BTreeMap, BTreeSet};

use ::program::implements::Called;
use ::program::{BlobId, Env, Error, MockHost, Program, code};
use abi::section::anyone::Anyone;
use files_trait::{Contents, EntryInfo, Node, Snapshot, Stood};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Kind as Whose, Profile, ResourceAddress};

use crate::tests_kept::{
    ORTHORY, ask, beside_a_workspace, make, orthory_keeps_page_seven, send, told, with_workspace,
};
use crate::*;

const LINK: [u8; 32] = [77; 32];
const VAN: &str = "/shared/shop/van.jpg";
const PICTURE: [u8; 5] = [1, 2, 3, 4, 5];
const FILE: BlobId = BlobId::Sha256([9; 32]);
const PARAGRAPH: BlockId = 1;
const IMAGE: BlockId = 2;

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
            let stands = path == VAN;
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
        other => panic!("{other:?}"),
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
    let dana = Profile {
        number: ORTHORY,
        name: "Dana".into(),
        kind: Whose::User,
    };
    host.identity_opening(Roster::from(vec![dana]), [(LINK.to_vec(), place)]);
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

fn picnic() -> MockHost {
    let host = beside(|request| Ok(hierarchy_trait::mock::kept(request, |_| None)));
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    write(&host, None, &format!("Bring a mat.\n\n![the van]({VAN})"));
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

fn asked_by(host: &MockHost, key: [u8; 32], query: Query) -> Result<Reply, Error> {
    let env = Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..MockHost::env(PROGRAM).signed(key.to_vec(), None)
    };
    Pages::query(&host.query(with_workspace(env)), query)
}

fn read(host: &MockHost, key: [u8; 32]) -> Result<Outside, Error> {
    let list = store::PageRequest::first(100);
    match asked_by(host, key, Query::Outside { list })? {
        Reply::Outside(outside) => Ok(outside.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn picture(host: &MockHost, block: BlockId, offset: u64) -> Result<OutsidePicture, Error> {
    match asked_by(host, LINK, Query::OutsidePicture { block, offset })? {
        Reply::OutsidePicture(picture) => Ok(picture.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn blocks(host: &MockHost) -> Vec<OutsideBlock> {
    let read = read(host, LINK).unwrap();
    let blocks = read.blocks.iter();
    blocks.map(|block| block.read().unwrap()).collect()
}

fn words(host: &MockHost) -> Vec<String> {
    blocks(host).into_iter().map(|block| block.text).collect()
}

#[test]
fn whoever_holds_a_pages_link_reads_it_as_it_stands_now_and_who_made_it() {
    let host = picnic();
    let first = read(&host, LINK).unwrap();
    assert_eq!((first.page, first.by.as_str()), (7, "Dana"));
    assert_eq!(first.next, None);
    assert_eq!(words(&host), ["page 7", "Bring a mat.", "the van"]);
    write(&host, Some(PARAGRAPH), "And a hat.");
    assert_eq!(words(&host).last().unwrap(), "And a hat.");
}

#[test]
fn a_picture_is_named_by_its_file_alone_and_comes_part_by_part() {
    let host = picnic();
    let shown = blocks(&host).swap_remove(IMAGE as usize);
    let url = "van.jpg".to_owned();
    assert_eq!((shown.id, shown.kind), (IMAGE, Kind::Image { url }));
    let part = |bytes: &[u8], ends| OutsidePicture {
        file: FILE,
        bytes: bytes.to_vec(),
        ends,
    };
    assert_eq!(picture(&host, IMAGE, 0), Ok(part(&[1, 2, 3], false)));
    assert_eq!(picture(&host, IMAGE, 3), Ok(part(&[4, 5], true)));
}

#[test]
fn a_picture_named_by_its_files_link_on_this_network_is_shown_and_no_other_is() {
    let host = picnic();
    let link =
        |chain: &str| format!("duck://{chain}/@ducktape-industries/files/shared/shop/van.jpg");
    let named = [
        (link("net-725bcad1"), true),
        (link("net-00000000"), false),
        ("/shared/shop/gone.jpg".to_owned(), false),
    ];
    for (url, is_shown) in named {
        let edits = vec![BlockEdit::SetKind {
            block: IMAGE,
            kind: Kind::Image { url: url.clone() },
        }];
        let edit = Op::Edit {
            page: 7,
            tag: 1,
            edits,
        };
        send(&host, ORTHORY, edit).unwrap();
        let picture = picture(&host, IMAGE, 0);
        assert_eq!(picture.is_ok(), is_shown, "{url}: {picture:?}");
    }
    assert_eq!(
        picture(&host, PARAGRAPH, 0).unwrap_err().code,
        code::NOT_FOUND
    );
}

#[test]
fn a_key_that_opens_no_live_page_everyone_reads_is_refused_in_one_way() {
    let refused = |host: &MockHost, key| read(host, key).unwrap_err();
    let host = picnic();
    let nothing_opened = refused(&host, [78; 32]);
    let another_program = ResourceAddress {
        program: "ducktape-industries/files".into(),
        ..page_seven()
    };
    let another_kind = ResourceAddress {
        kind: "block".into(),
        ..page_seven()
    };
    let numbered = ["+7", "07", "8", "seven"].map(|id| ResourceAddress {
        id: id.into(),
        ..page_seven()
    });
    let places = [another_program, another_kind].into_iter().chain(numbered);
    for place in places {
        open(&host, place.clone());
        assert_eq!(refused(&host, LINK), nothing_opened, "{place:?}");
        assert_eq!(picture(&host, IMAGE, 0).unwrap_err(), nothing_opened);
    }
    open(&host, page_seven());
    send(&host, ORTHORY, Op::RemovePage { page: 7 }).unwrap();
    assert_eq!(refused(&host, LINK), nothing_opened);
    send(&host, ORTHORY, Op::BringBack { page: 7 }).unwrap();
    assert_eq!(words(&host)[0], "page 7");

    let kept = beside(orthory_keeps_page_seven);
    send(&kept, ORTHORY, make(7, Place::Shared)).unwrap();
    told(&kept, 7).unwrap();
    assert_eq!(refused(&kept, LINK), nothing_opened);
}

#[test]
fn a_closed_network_answers_a_stranger_what_a_link_shows_and_nothing_else_of_pages() {
    let declared: Anyone = abi::decode(&::program::schema::anyone::<Pages>()).unwrap();
    assert_eq!(declared.queries, BTreeSet::from([43, 44]));
    assert_eq!(declared.rows, BTreeSet::new());
}

#[test]
fn an_account_reads_a_page_by_its_number_and_never_by_what_a_link_shows() {
    let host = picnic();
    let list = store::PageRequest::first(100);
    let refused = ask(&host, ORTHORY, Query::Outside { list }).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}
