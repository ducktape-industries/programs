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

const SNAPSHOT: [u8; 32] = [7; 32];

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

fn spans(ctx: &QueryCtx, file: BlobId) -> files::Reply {
    let chunk = ctx.get(abi::encode(&file)).map(|chunk| files::Spans {
        size: 2,
        meta: BTreeMap::new(),
        spans: vec![files::Span {
            blob: abi::decode(&chunk).unwrap(),
            from: 0,
            len: 2,
        }],
    });
    files::Reply::Spans(chunk)
}

fn with_files() -> (Talk, MockHost) {
    let chat = Talk::with_room(Posting::Anyone);
    let named = MockHost::default();
    chat.store
        .sibling::<FilesAtSnapshots>(files::PROGRAM, &named);
    (chat, named)
}

fn filed(chat: &Talk, named: &MockHost, path: &str, bytes: &[u8]) -> (BlobId, BlobId) {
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

fn files_let_go(chat: &Talk, path: &str) {
    chat.store
        .exec(MockHost::env(files::PROGRAM))
        .blob_release_lines(path.as_bytes().to_vec());
}

fn held(chat: &Talk, id: &BlobId) -> bool {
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
