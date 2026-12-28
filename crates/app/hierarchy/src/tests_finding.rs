//! links_found over a MockHost whose programs say what each thing of theirs is called: a folder's name
//! finds what sits right in it, by the name it has now, page by page, but for one its owner alone
//! reads, and not before the folders from an earlier build are read.
use ::program::{Blob, Error, MockHost, Program, QueryCtx, code, interface_code};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use programs_contract::mock::ROSTERED;
use store::found::{FoundBy, FoundLink, LinksFound};
use store::labels::{Labels, LinkPreviews};

use crate::finding::{NOTED, note_page};
use crate::state::BY_NAME;
use crate::tests::{file, host, make, send};
use crate::*;

const TECH: u64 = 21;
const PAGES: &str = "ducktape-industries/pages";
const PAGE: &str = "@ducktape-industries/pages/7";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkPreviews(LinkPreviews),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Told {
    LinkPreviews(Labels),
}

/// A program the workspace knows nothing of but the query every program answers alike.
struct Shelf;

impl Program for Shelf {
    const NAME: &'static str = "shelf";
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = ();
    type Query = Asked;
    type Reply = Told;

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Told, Error> {
        let Asked::LinkPreviews(ask) = asked;
        let labels = store::labels::answer(ctx, ask, |path| {
            let item = path.join("/");
            Ok((item != "nameless").then(|| format!("The {item}")))
        });
        labels.map(Told::LinkPreviews)
    }
}

fn unread() -> MockHost {
    let host = host();
    for program in ["chat", PAGES] {
        host.sibling::<Shelf>(program, &MockHost::default());
    }
    let shelf = Blob {
        kind: "program".into(),
        body: interface_code::<Shelf>(),
    };
    host.borrow_mut().blobs.insert(ROSTERED, shelf);
    host
}

fn network() -> MockHost {
    let host = unread();
    Hierarchy::init(&host.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    host
}

fn page(host: &MockHost, text: &str, page: PageRequest) -> Result<PageResponse<FoundLink>, Error> {
    let asked = Query::LinksFound(LinksFound {
        text: text.into(),
        page,
    });
    match Hierarchy::query(&host.query(MockHost::env(PROGRAM)), asked)? {
        Reply::LinksFound(found) => Ok(found.filter_map(|link| link.read())),
        other => panic!("{other:?}"),
    }
}

fn finds(host: &MockHost, text: &str) -> Vec<[String; 2]> {
    let found = page(host, text, PageRequest::default()).unwrap();
    assert_eq!(found.next, None);
    let links = found.items.into_iter().map(|link| {
        assert_eq!(link.by, FoundBy::Name);
        [link.address, link.name]
    });
    links.collect()
}

fn filed_last(host: &MockHost, address: &str, folder: FolderId) {
    file(host, address, Parent::Folder(folder), Spot::Last).unwrap();
}

fn names(host: &MockHost) -> Vec<String> {
    let ctx = host.query(MockHost::env(PROGRAM));
    let words = BY_NAME.all(&ctx).unwrap().into_iter();
    words.map(|(rest, _)| rest).collect()
}

#[test]
fn a_folders_name_finds_what_sits_right_in_it_as_its_own_program_calls_it() {
    let host = network();
    let engineering = make(&host, "Engineering", None, Spot::Last);
    let calls = make(&host, "Voice calls", Some(engineering), Spot::Last);
    for address in ["chat/all", PAGE, "chat/nameless"] {
        filed_last(&host, address, engineering);
    }
    filed_last(&host, "chat/huddle", calls);
    file(&host, "chat/top", Parent::Top, Spot::Last).unwrap();
    let within = [
        ["chat/all", "Engineering / The all"],
        [PAGE, "Engineering / The 7"],
    ];
    assert_eq!(finds(&host, " engin "), within);
    let one_word_in = [["chat/huddle", "Voice calls / The huddle"]];
    assert_eq!(finds(&host, "calls"), one_word_in);
    for nothing in ["gineering", "all", "top"] {
        assert!(finds(&host, nothing).is_empty(), "{nothing}");
    }
}

#[test]
fn a_page_at_a_time_reads_every_folder_once_even_where_two_of_its_words_start_so() {
    let host = network();
    let both = make(&host, "Design of designs", None, Spot::Last);
    make(&host, "Design, empty", None, Spot::Last);
    let other = make(&host, "Old designs", None, Spot::Last);
    for (address, folder) in [("chat/a", both), ("chat/b", both), ("chat/c", other)] {
        filed_last(&host, address, folder);
    }
    let mut read = Vec::new();
    let mut after = None;
    loop {
        let found = page(&host, "design", PageRequest::resume(after, 1)).unwrap();
        assert!(found.items.len() <= 1);
        read.extend(found.items.into_iter().map(|link| link.address));
        after = found.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(read, ["chat/a", "chat/b", "chat/c"]);
}

#[test]
fn a_folder_is_found_by_the_name_it_has_now_and_by_none_once_it_is_deleted() {
    let host = network();
    let folder = make(&host, "Engineering", None, Spot::Last);
    filed_last(&host, "chat/all", folder);
    let name = "Building things".to_owned();
    send(&host, TECH, Op::RenameFolder { folder, name }).unwrap();
    assert!(finds(&host, "engineering").is_empty());
    assert_eq!(finds(&host, "things").len(), 1);
    send(&host, TECH, Op::DeleteFolder { folder }).unwrap();
    assert_eq!(names(&host), Vec::<String>::new());
}

#[test]
fn the_names_within_a_personal_workspace_are_kept_out_of_what_everyone_is_found_by() {
    let host = network();
    let kept = Op::CreateKept {
        name: "My own".into(),
        description: String::new(),
        spot: Spot::Last,
    };
    send(&host, TECH, kept).unwrap();
    let own: FolderId = abi::decode(&host.borrow().output).unwrap();
    let folder = make(&host, "Doubts", Some(own), Spot::Last);
    let name = "Worries".to_owned();
    send(&host, TECH, Op::RenameFolder { folder, name }).unwrap();
    make(&host, "Shared", None, Spot::Last);
    assert_eq!(names(&host), ["shared"]);
}

#[test]
fn nothing_is_found_until_the_folders_from_before_are_read() {
    let host = unread();
    for name in ["Engineering", "Design"] {
        let folder = make(&host, name, None, Spot::Last);
        filed_last(&host, &format!("chat/{folder}"), folder);
    }
    let ctx = host.exec(MockHost::env(PROGRAM));
    for (word, folder) in [("engineering", 1), ("design", 2)] {
        BY_NAME.remove(&ctx, &(word.to_owned(), folder));
    }
    let refused = page(&host, "design", PageRequest::default()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    while !note_page(&ctx, 1).unwrap() {
        assert!(!NOTED.whole(&ctx).unwrap());
    }
    assert_eq!(finds(&host, "design"), [["chat/2", "Design / The 2"]]);
}
