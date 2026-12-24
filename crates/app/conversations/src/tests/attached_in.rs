//! The files a conversation's messages hold, newest message first: threads counted, the same bytes
//! told by the same chunks, and following an edit, a delete, a block and an upgrade.
use ::program::{BlobId, MockHost};
use abi::open::Open;

use super::attachments::{SNAPSHOT, filed, files_let_go, held, sealed, with_files};
use super::blocked::{ask_as, blocks};
use super::search::{ADA_KEY, chain, send};
use super::{ADA, BO, GENERAL, Talk, at, delete, room};
use crate::attached::HOLDING;
use crate::message::Attachment;
use crate::state::{ATTACHED, newest_first, seq_key};
use crate::{Block, Op, PageRequest, Principal, Query, Reply};

fn file(message: &str, name: &str) -> Block {
    Block::Attachment(Attachment {
        path: format!("/chat/general/{message}/{name}"),
        snapshot: SNAPSHOT,
        name: name.into(),
        size: 2,
        content_type: "image/png".into(),
    })
}

fn sent(message: &str, files: &[&str], thread: Option<u64>) -> Op {
    Op::Post {
        at: at(GENERAL, thread),
        message_id: message.into(),
        blocks: files.iter().map(|name| file(message, name)).collect(),
        in_timeline: false,
    }
}

fn put(chat: &Talk, named: &MockHost, message: &str, name: &str, bytes: &[u8]) -> BlobId {
    let path = format!("/chat/general/{message}/{name}");
    filed(chat, named, &path, bytes).1
}

fn asked(page: PageRequest) -> Query {
    Query::AttachedIn {
        resource: room(GENERAL),
        page,
    }
}

type Listed = (Vec<(u64, String, Vec<BlobId>)>, Option<Vec<u8>>);

fn listed(chat: &Talk, who: &Principal, page: PageRequest) -> Listed {
    let Reply::AttachedIn(page) = ask_as(chat, who, asked(page)) else {
        panic!("AttachedIn answers AttachedIn");
    };
    let rows = page.items.iter().filter_map(Open::read);
    let rows = rows.map(|row| (row.seq, row.file.name, row.chunks));
    (rows.collect(), page.next)
}

fn names(chat: &Talk, who: &Principal) -> Vec<(u64, String)> {
    let (rows, _) = listed(chat, who, PageRequest::every());
    rows.into_iter().map(|(seq, name, _)| (seq, name)).collect()
}

fn named(rows: &[(u64, &str)]) -> Vec<(u64, String)> {
    let rows = rows.iter();
    rows.map(|(seq, name)| (*seq, (*name).to_owned())).collect()
}

#[test]
fn a_rooms_files_are_listed_newest_message_first_with_its_threads_counted() {
    let (mut chat, files) = with_files();
    blocks(&chat, &[]);
    put(&chat, &files, "m1", "a.png", b"aa");
    put(&chat, &files, "m1", "b.png", b"bb");
    put(&chat, &files, "m3", "c.png", b"cc");
    chat.ok(&ADA, sent("m1", &["a.png", "b.png"], None));
    chat.post(&BO, "m2", "nice ones", None);
    chat.ok(&BO, sent("m3", &["c.png"], Some(1)));
    let all = named(&[(3, "c.png"), (1, "a.png"), (1, "b.png")]);
    assert_eq!(names(&chat, &ADA), all);
    let (first, next) = listed(&chat, &ADA, PageRequest::first(1));
    assert_eq!(first.len(), 1, "a page counts messages that hold a file");
    assert!(next.is_some(), "an older message holds two");
    let (rest, next) = listed(&chat, &ADA, PageRequest::resume(next, 1));
    assert_eq!(rest.len(), 2);
    assert_eq!(next, None, "m2 holds none, so it takes no page");
}

#[test]
fn a_file_attached_again_is_told_by_the_chunks_the_first_one_has() {
    let (mut chat, files) = with_files();
    blocks(&chat, &[]);
    let first = put(&chat, &files, "m1", "duck.png", b"qq");
    let again = put(&chat, &files, "m2", "duck.png", b"qq");
    assert_eq!(first, again, "a blob is named by its bytes");
    chat.ok(&ADA, sent("m1", &["duck.png"], None));
    chat.ok(&BO, sent("m2", &["duck.png"], None));
    let (rows, _) = listed(&chat, &ADA, PageRequest::every());
    let chunks: Vec<_> = rows.into_iter().map(|(.., chunks)| chunks).collect();
    assert_eq!(chunks, [[first], [first]]);
    for message in ["m1", "m2"] {
        files_let_go(&chat, &format!("/chat/general/{message}/duck.png"));
    }
    chat.ok(&ADA, delete(1));
    assert_eq!(names(&chat, &ADA), named(&[(2, "duck.png")]));
    assert!(held(&chat, &first), "the second message holds its own");
    chat.ok(&BO, delete(2));
    assert!(!held(&chat, &first), "gone with the last that named it");
}

#[test]
fn a_file_an_edit_drops_leaves_the_list_and_so_does_one_nobody_holds() {
    let (mut chat, files) = with_files();
    blocks(&chat, &[]);
    put(&chat, &files, "m1", "a.png", b"aa");
    put(&chat, &files, "m1", "b.png", b"bb");
    chat.ok(&ADA, sent("m1", &["a.png", "b.png", "gone.png"], None));
    assert_eq!(names(&chat, &ADA), named(&[(1, "a.png"), (1, "b.png")]));
    let edited = |blocks| Op::Edit {
        resource: room(GENERAL),
        seq: 1,
        blocks,
        base_rev: None,
    };
    chat.ok(&ADA, edited(vec![file("m1", "b.png")]));
    assert_eq!(names(&chat, &ADA), named(&[(1, "b.png")]));
    chat.ok(&ADA, edited(vec![Block::paragraph("none")]));
    assert_eq!(names(&chat, &ADA), []);
    assert_eq!(HOLDING.all(&chat.next(&ADA)).unwrap(), []);
}

#[test]
fn a_file_of_a_sealed_folder_is_held_but_not_listed() {
    let (mut chat, files) = with_files();
    blocks(&chat, &[]);
    put(&chat, &files, "m1", "a.png", b"aa");
    let path = "/chat/general/m1/b.png";
    let (object, chunk) = filed(&chat, &files, path, b"bb");
    sealed(&files, &object);
    chat.ok(&ADA, sent("m1", &["a.png", "b.png"], None));
    assert_eq!(names(&chat, &ADA), named(&[(1, "a.png")]));
    files_let_go(&chat, path);
    assert!(held(&chat, &chunk));
}

#[test]
fn a_file_of_an_author_its_reader_blocks_is_listed_for_everyone_else() {
    let (mut chat, files) = with_files();
    put(&chat, &files, "m1", "a.png", b"aa");
    blocks(&chat, &[(2, 1)]);
    chat.ok(&ADA, sent("m1", &["a.png"], None));
    assert_eq!(names(&chat, &BO), []);
    assert_eq!(names(&chat, &ADA), named(&[(1, "a.png")]));
}

#[test]
fn an_upgrade_lists_the_messages_that_held_a_file_before_it() {
    let chain = chain();
    let run = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    send(&chain, ADA_KEY, &super::post(GENERAL, "m1", "words", None));
    let key = super::key(GENERAL);
    let line = |name: &str| (name.to_owned(), SNAPSHOT, key.clone(), 1);
    let object = BlobId::Sha256([3; 32]);
    ATTACHED.put(&run(), &line("/a"), &object);
    ATTACHED.put(&run(), &line("/b"), &object);
    moves::walked(run, crate::upgrade::MOVES);
    let holding = HOLDING.all(&run()).unwrap();
    assert_eq!(holding, [(seq_key(&key), newest_first(1))]);
}
