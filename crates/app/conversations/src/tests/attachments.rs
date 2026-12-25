//! Files a message carries: an attachment block keeps its tag, a message of attachments alone
//! posts, search finds it by a file's name, and mentions and tags read nothing in it.
use std::collections::BTreeMap;

use ::program::{BlobId, HashKind, ProgramId};

use super::*;
use crate::Block;
use crate::message::Attachment;

fn attachment(name: &str) -> Block {
    Block::Attachment(Attachment {
        path: format!("/chat/general/m1/{name}"),
        snapshot: [7; 32],
        name: name.into(),
        size: 12,
        content_type: "text/plain".into(),
    })
}

#[test]
fn stored_blocks_keep_their_tags() {
    assert_eq!(borsh::to_vec(&Block::Divider).unwrap(), [3]);
    assert_eq!(borsh::to_vec(&attachment("a")).unwrap()[0], 4);
}

#[test]
fn a_message_of_files_alone_posts_and_search_finds_it_by_name() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let blocks = vec![attachment("report.pdf"), attachment("@user2 #ship.txt")];
    chat.ok(
        &ADA,
        Op::Post {
            at: at("general", None),
            message_id: "m1".into(),
            blocks: blocks.clone(),
            in_timeline: false,
        },
    );
    let row = chat.message(1);
    assert_eq!(row.blocks, blocks, "a typed name in a file name is text");
    assert_eq!(row.text, "report.pdf @user2 #ship.txt");
    assert!(row.tags.is_empty());
    assert_eq!(chat.search("report"), [1]);
}

#[test]
fn an_edit_keeps_the_attachments_it_sends() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let file = attachment("plan.txt");
    chat.ok(
        &ADA,
        Op::Post {
            at: at("general", None),
            message_id: "m1".into(),
            blocks: vec![Block::paragraph("first"), file.clone()],
            in_timeline: false,
        },
    );
    chat.ok(
        &ADA,
        Op::Edit {
            resource: room("general"),
            seq: 1,
            blocks: vec![Block::paragraph("second"), file.clone()],
            base_rev: Some(0),
        },
    );
    let row = chat.message(1);
    assert_eq!(row.blocks, [Block::paragraph("second"), file]);
    assert_eq!(chat.search("plan"), [1]);
    assert!(chat.search("first").is_empty());
}

pub(super) const SNAPSHOT: [u8; 32] = [7; 32];

struct FilesAtSnapshots;

impl Program for FilesAtSnapshots {
    const NAME: &'static str = files::PROGRAM;
    type Op = files::Op;
    type Query = files::Query;
    type Reply = files::Reply;

    fn execute(_: &ExecCtx, _: files::Op) -> Result<(), ::program::Error> {
        Err(::program::invalid("the files stand-in takes no op"))
    }

    fn query(ctx: &QueryCtx, query: files::Query) -> Result<files::Reply, ::program::Error> {
        let (path, at) = match query {
            files::Query::Stat { path, at } => (path, at),
            files::Query::Spans { file, .. } => return Ok(spans(ctx, file)),
            _ => return Err(::program::invalid("the files stand-in was not asked this")),
        };
        if at.is_none() {
            return at_the_head(ctx, path);
        }
        let Some(file) = ctx.get(abi::encode(&(path.clone(), at))) else {
            return Err(::program::not_found(format!(
                "{path} is pruned on this node"
            )));
        };
        let node = files::Node::File {
            file: abi::decode(&file).unwrap(),
            size: 2,
            exec: false,
        };
        let entry = files::EntryInfo {
            path,
            node,
            meta: BTreeMap::new(),
        };
        Ok(files::Reply::Stat {
            snapshot: at,
            entry: Some(entry),
        })
    }
}

const HEAD: BlobId = BlobId::Sha256([9; 32]);

fn at_the_head(ctx: &QueryCtx, path: String) -> Result<files::Reply, ::program::Error> {
    let nowhere: Option<BlobId> = None;
    let entry = ctx.get(abi::encode(&(path.clone(), nowhere))).map(|kept| {
        let (file, put_for): (BlobId, String) = abi::decode(&kept).unwrap();
        files::EntryInfo {
            path,
            node: files::Node::File {
                file,
                size: 2,
                exec: false,
            },
            meta: BTreeMap::from([(files_contract::PUT_FOR.to_owned(), put_for)]),
        }
    });
    Ok(files::Reply::Stat {
        snapshot: Some(HEAD),
        entry,
    })
}

fn still_there(named: &MockHost, path: &str, object: BlobId, put_for: &str) {
    let nowhere: Option<BlobId> = None;
    named.borrow_mut().state.insert(
        abi::encode(&(path.to_owned(), nowhere)),
        abi::encode(&(object, put_for.to_owned())),
    );
}

fn commits(chat: &Talk) -> Vec<(u64, files::Op)> {
    (chat.store.take_emissions().into_iter().enumerate())
        .filter(|(_, sent)| sent.target == files::PROGRAM)
        .map(|(nth, sent)| (nth as u64, abi::decode(&sent.payload).unwrap()))
        .collect()
}

fn removed(op: &files::Op) -> (Option<BlobId>, Vec<files::Change>) {
    let files::Op::Commit { base, changes, .. } = op else {
        panic!("a message's files leave in a commit: {op:?}");
    };
    (*base, changes.clone())
}

fn answered(chat: &mut Talk, seq: u64, outcome: ::program::Outcome) {
    let ctx = chat.next(&ADA);
    let id = ::program::MessageId {
        program: crate::PROGRAM.into(),
        seq,
    };
    crate::Conversations::reply(&ctx, &id, &outcome).unwrap();
}

fn refusals(chat: &Talk, message_id: &str) -> Vec<crate::Refused> {
    let Reply::Refused(refused) = chat.ask(Query::Refused {
        message_id: message_id.into(),
    }) else {
        panic!("Refused answers Refused");
    };
    refused
}

fn wrap_of(file: &BlobId) -> Vec<u8> {
    abi::encode(&(files_contract::sealed::WRAP.to_owned(), *file))
}

pub(super) fn sealed(named: &MockHost, file: &BlobId) {
    let key = abi::encode(&"its key".to_owned());
    named.borrow_mut().state.insert(wrap_of(file), key);
}

fn length_of(file: &BlobId) -> Vec<u8> {
    abi::encode(&(crate::SOUND_MS.to_owned(), *file))
}

pub(super) fn recorded(named: &MockHost, file: &BlobId) {
    let length = abi::encode(&"2780".to_owned());
    named.borrow_mut().state.insert(length_of(file), length);
}

fn spans(ctx: &QueryCtx, file: BlobId) -> files::Reply {
    let chunk = ctx.get(abi::encode(&file)).map(|chunk| files::Spans {
        size: 2,
        meta: (ctx.get(wrap_of(&file)).into_iter())
            .map(|key| {
                (
                    files_contract::sealed::WRAP.to_owned(),
                    abi::decode(&key).unwrap(),
                )
            })
            .chain(
                (ctx.get(length_of(&file)).into_iter())
                    .map(|length| (crate::SOUND_MS.to_owned(), abi::decode(&length).unwrap())),
            )
            .collect(),
        spans: vec![files::Span {
            blob: abi::decode(&chunk).unwrap(),
            from: 0,
            len: 2,
        }],
    });
    files::Reply::Spans(chunk)
}

pub(super) fn with_files() -> (Talk, MockHost) {
    let chat = Talk::with_room(Posting::Anyone);
    let named = MockHost::default();
    chat.store
        .sibling::<FilesAtSnapshots>(files::PROGRAM, &named);
    (chat, named)
}

pub(super) fn filed(chat: &Talk, named: &MockHost, path: &str, bytes: &[u8]) -> (BlobId, BlobId) {
    let files = chat.store.exec(MockHost::env(files::PROGRAM));
    let on = path.as_bytes().to_vec();
    let chunk_line = [on.as_slice(), b"/0".as_slice()].concat();
    let chunk = files
        .blob_put_on(HashKind::Sha256, "chunk", bytes.to_vec(), chunk_line)
        .unwrap();
    let object = files
        .blob_put_on(HashKind::Sha256, "file", abi::encode(&chunk), on)
        .unwrap();
    let at = Some(BlobId::Sha256(SNAPSHOT));
    let state = &mut named.borrow_mut().state;
    state.insert(abi::encode(&(path.to_owned(), at)), abi::encode(&object));
    state.insert(abi::encode(&object), abi::encode(&chunk));
    (object, chunk)
}

pub(super) fn files_let_go(chat: &Talk, path: &str) {
    chat.store
        .exec(MockHost::env(files::PROGRAM))
        .blob_release_lines(path.as_bytes().to_vec());
}

pub(super) fn held(chat: &Talk, id: &BlobId) -> bool {
    chat.store.borrow().blobs.contains_key(id)
}

fn attached(chat: &Talk, path: &str) -> Option<BlobId> {
    let Reply::Attached(object) = chat.ask(Query::Attached {
        path: path.into(),
        snapshot: SNAPSHOT,
    }) else {
        panic!("Attached answers Attached");
    };
    object
}

fn posted(chat: &mut Talk, blocks: Vec<Block>) {
    chat.ok(
        &ADA,
        Op::Post {
            at: at("general", None),
            message_id: "m1".into(),
            blocks,
            in_timeline: false,
        },
    );
}

#[test]
fn a_folded_attachment_is_held_and_a_folded_notice_is_refused() {
    let (mut chat, named) = with_files();
    let path = "/chat/general/m1/plan.txt";
    let (object, _) = filed(&chat, &named, path, b"hi");
    let folded = Block::Details {
        summary: Vec::new(),
        blocks: vec![attachment("plan.txt")],
    };
    posted(&mut chat, vec![Block::paragraph("Plan:"), folded]);
    files_let_go(&chat, path);
    assert!(held(&chat, &object), "a folded file is held as any is");
    assert_eq!(attached(&chat, path), Some(object));
    let notice = crate::Notice {
        kind: "check".into(),
        group: "g".into(),
        subject: "s".into(),
        link: None,
        status: crate::message::Status::Passed,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let hidden = Block::Details {
        summary: Vec::new(),
        blocks: vec![Block::Notice(notice)],
    };
    let refused = chat.refused(
        &ADA,
        Op::Post {
            at: at("general", None),
            message_id: "m2".into(),
            blocks: vec![hidden],
            in_timeline: false,
        },
    );
    assert_eq!(
        refused, "invalid_input",
        "a notice is posted whole with Notify"
    );
}

#[test]
fn a_posted_attachment_holds_its_file_until_its_message_is_deleted() {
    let (mut chat, named) = with_files();
    let path = "/chat/general/m1/plan.txt";
    let (object, chunk) = filed(&chat, &named, path, b"hi");
    posted(&mut chat, vec![attachment("plan.txt")]);
    files_let_go(&chat, path);
    assert!(
        held(&chat, &object),
        "the file object outlives files letting it go"
    );
    assert!(held(&chat, &chunk), "and so do its chunks");
    assert_eq!(attached(&chat, path), Some(object));
    chat.post(&BO, "m2", "a reply", Some(1));
    assert!(
        held(&chat, &object),
        "a reply rewrites the root and keeps its holds"
    );
    chat.ok(&ADA, delete(1));
    assert!(!held(&chat, &object));
    assert!(!held(&chat, &chunk));
    assert_eq!(attached(&chat, path), None);
}

#[test]
fn an_edit_lets_go_of_the_files_it_drops_and_holds_the_ones_it_keeps() {
    let (mut chat, named) = with_files();
    let kept_path = "/chat/general/m1/plan.txt";
    let dropped_path = "/chat/general/m1/notes.txt";
    let (kept, kept_chunk) = filed(&chat, &named, kept_path, b"ab");
    let (dropped, dropped_chunk) = filed(&chat, &named, dropped_path, b"cd");
    posted(
        &mut chat,
        vec![attachment("plan.txt"), attachment("notes.txt")],
    );
    files_let_go(&chat, kept_path);
    files_let_go(&chat, dropped_path);
    chat.ok(
        &ADA,
        Op::Edit {
            resource: room("general"),
            seq: 1,
            blocks: vec![Block::paragraph("one file"), attachment("plan.txt")],
            base_rev: Some(0),
        },
    );
    assert!(held(&chat, &kept));
    assert!(held(&chat, &kept_chunk));
    assert!(!held(&chat, &dropped));
    assert!(!held(&chat, &dropped_chunk));
    assert_eq!(attached(&chat, kept_path), Some(kept));
    assert_eq!(attached(&chat, dropped_path), None);
}

#[test]
fn an_attachment_files_cannot_name_posts_with_nothing_held() {
    let (mut chat, _named) = with_files();
    posted(&mut chat, vec![attachment("gone.txt")]);
    assert_eq!(chat.message(1).blocks, [attachment("gone.txt")]);
    assert_eq!(attached(&chat, "/chat/general/m1/gone.txt"), None);
    let chat_id: ProgramId = crate::PROGRAM.into();
    let lines = chat.store.borrow().lines.clone();
    assert!(lines.keys().all(|(holder, _)| *holder != chat_id));
}

#[test]
fn conversations_says_no_block_reads_an_attachments_chunks() {
    let (mut chat, named) = with_files();
    filed(&chat, &named, "/chat/general/m1/plan.txt", b"hi");
    posted(&mut chat, vec![attachment("plan.txt")]);
    let said = (crate::PROGRAM.into(), files_contract::CHUNK.to_owned());
    assert!(chat.store.borrow().unread.contains(&said));
}

#[test]
fn a_deleted_message_takes_its_own_files_out_of_files_and_no_other() {
    let (mut chat, named) = with_files();
    let own = "/chat/general/m1/plan.txt";
    let shared = "/chat/general/m1/shared.txt";
    let replaced = "/chat/general/m1/replaced.txt";
    let (object, _) = filed(&chat, &named, own, b"ab");
    let (other, _) = filed(&chat, &named, shared, b"cd");
    filed(&chat, &named, replaced, b"ef");
    let files = ["plan.txt", "shared.txt", "replaced.txt", "gone.txt"];
    posted(&mut chat, files.map(attachment).to_vec());
    still_there(&named, own, object, "m1");
    still_there(&named, shared, other, "m9");
    still_there(&named, replaced, other, "m1");
    commits(&chat);
    chat.ok(&ADA, delete(1));
    let sent = commits(&chat);
    let [(_, commit)] = sent.as_slice() else {
        panic!("one commit: {sent:?}");
    };
    let gone = files::Change::Remove { path: own.into() };
    assert_eq!(
        removed(commit),
        (Some(HEAD), vec![gone]),
        "what was put for another message, saved over since or gone already is left alone"
    );
    assert!(refusals(&chat, "m1").is_empty());
}

#[test]
fn a_file_files_refuses_to_let_go_is_told_beside_the_message_that_named_it() {
    let (mut chat, named) = with_files();
    let path = "/chat/general/m1/plan.txt";
    let (object, _) = filed(&chat, &named, path, b"ab");
    posted(
        &mut chat,
        vec![Block::paragraph("Plan:"), attachment("plan.txt")],
    );
    still_there(&named, path, object, "m1");
    commits(&chat);
    chat.ok(
        &ADA,
        Op::Edit {
            resource: room("general"),
            seq: 1,
            blocks: vec![Block::paragraph("Plan: none")],
            base_rev: Some(0),
        },
    );
    let sent = commits(&chat);
    let [(seq, _)] = sent.as_slice() else {
        panic!("one commit: {sent:?}");
    };
    let guarded = ::program::unauthorized("/chat keeps a write list");
    answered(&mut chat, *seq, ::program::Outcome::Rejected(guarded));
    let kept = crate::Refused {
        program: files::PROGRAM.into(),
        files: vec![path.to_owned()],
        why: "/chat keeps a write list".into(),
    };
    assert_eq!(refusals(&chat, "m1"), [kept]);
    assert_eq!(
        chat.message(1).blocks,
        [Block::paragraph("Plan: none")],
        "the edit stands"
    );
}

#[test]
fn a_notice_is_drawn_with_the_messages_first_picture() {
    let (mut chat, named) = with_files();
    let path = "/chat/general/m1/duck.png";
    let (_, chunk) = filed(&chat, &named, path, b"hi");
    let Block::Attachment(named_text) = attachment("duck.png") else {
        panic!("an attachment is one")
    };
    let picture = Block::Attachment(Attachment {
        content_type: "image/png".into(),
        ..named_text
    });
    let blocks = vec![attachment("plan.txt"), picture];
    posted(&mut chat, blocks.clone());
    let ctx = chat.next(&ADA);
    let drawn = crate::worded::picture(&ctx, &blocks).unwrap().unwrap();
    assert_eq!(drawn.content_type, "image/png");
    assert_eq!((drawn.size, drawn.chunks), (2, vec![chunk]));
    assert_eq!(crate::worded::picture(&ctx, &blocks[..1]).unwrap(), None);
}
