//! The files chat puts here for messages from another network, beside files itself on a network
//! founded with chat's root: each message has its own, which stays, and its bytes with it, while
//! that message or a write still waiting to land on it names it, and goes after.
use std::cell::{Cell, RefCell};

use abi::open::Open;
use files::paths::{Owner, Root};
use messaging_trait::Brought;
use written_trait::{Did, Written};

use super::*;
use crate::BlobId;
use crate::arriving::{COPIES, COPIES_ALL_SHARED};

const DUSK: &[u8] = b"the pond at dusk";

thread_local! {
    static CHAT_HAS_A_ROOT: Cell<bool> = const { Cell::new(true) };
    static TOLD: RefCell<Option<Open<Did>>> = const { RefCell::new(None) };
}

/// The trait `messaging` as conversations built later does it: a post brought to a room is told to the
/// room's program in words the test has set, which may be of a kind that program does not know.
mod newer {
    use super::*;
    pub use messaging_trait::{Op, Query, Reply};

    pub trait Tells: ::program::Program {
        fn did() -> Open<Did>;
    }

    pub fn take<P: Tells>(ctx: &::program::ExecCtx, op: Op) -> Result<(), Error> {
        let Op::Bring {
            resource,
            author,
            brought: Brought::Post { message_id, .. },
        } = op
        else {
            return Ok(());
        };
        let written = Written {
            resource,
            seq: 1,
            message_id,
            author,
            did: P::did(),
        };
        written_trait::tell(ctx, written);
        Ok(())
    }

    pub fn answer<P: Tells>(_: &::program::QueryCtx, _: Query) -> Result<Reply, Error> {
        Err(::program::invalid(format!(
            "the newer {} answers nothing",
            P::NAME
        )))
    }
}

struct NewerConversations;

impl newer::Tells for NewerConversations {
    fn did() -> Open<Did> {
        TOLD.with(|told| told.borrow().clone().unwrap())
    }
}

impl ::program::Program for NewerConversations {
    const NAME: &'static str = conversations::PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(NewerConversations: newer));
    type Op = conversations::Op;
    type Query = conversations::Query;
    type Reply = conversations::Reply;

    fn execute(_: &::program::ExecCtx, _: conversations::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &::program::QueryCtx,
        _: conversations::Query,
    ) -> Result<conversations::Reply, Error> {
        Err(::program::invalid("chat asks this one by the trait alone"))
    }
}

struct Roster;

impl ::program::Program for Roster {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &::program::ExecCtx, _: programs::Op) -> Result<(), Error> {
        Err(::program::invalid("the roster stand-in takes no op"))
    }

    fn query(ctx: &::program::QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        let program = match query {
            programs::Query::Program(program) => program,
            programs::Query::Renames(_) => return Ok(programs::Reply::Renames(Vec::new())),
            _ => return Err(::program::invalid("the roster stand-in answers no other")),
        };
        let chats = Root {
            name: crate::FILES_ROOT.into(),
            depth: 2,
            owner: Some(Owner::Program(crate::PROGRAM.into())),
        };
        let roots: Vec<Root> = CHAT_HAS_A_ROOT
            .with(Cell::get)
            .then_some(chats)
            .into_iter()
            .collect();
        let params = match program == files::PROGRAM {
            true => abi::encode(&roots),
            false => Vec::new(),
        };
        Ok(programs::Reply::Program {
            height: ctx.env().height,
            entry: Some(programs::Entry {
                program,
                code: BlobId::Sha256([0; 32]),
                params,
            }),
        })
    }
}

pub(super) fn beside_files() -> MockChain {
    let mut chain = chain();
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat::<Roster>(programs::PROGRAM);
    chain.register(files::PROGRAM, 904);
    chain.register(ownership::PROGRAM, 905);
    chain
}

fn attach(id: &str, (block, file): &(Block, File)) -> Wire {
    posting("general", id, vec![block.clone()], vec![file.clone()])
}

fn edit(id: &str, blocks: Vec<Block>, files: Vec<File>) -> Wire {
    Wire::Edit {
        room: "general".into(),
        message: Named::There(id.into()),
        blocks,
        base_rev: None,
        files,
    }
}

fn edit_to_text(id: &str, text: &str) -> Wire {
    edit(id, vec![Block::paragraph(text)], Vec::new())
}

fn delete(id: &str) -> Wire {
    Wire::Delete {
        room: "general".into(),
        message: Named::There(id.into()),
    }
}

fn received(chain: &MockChain, file: &File, bytes: &[u8]) {
    chain.put_blob(files::CHUNK, bytes.to_vec()).unwrap();
    fetched(chain, &file.chunks[0], role::Carrying::Received).unwrap();
}

fn chunk(file: &File) -> BlobId {
    BlobId::Sha256(file.chunks[0].sha256)
}

fn received_and_let_go(chain: &MockChain, file: &File, bytes: &[u8]) {
    received(chain, file, bytes);
    chain.end_custody_as_its_putter_does(&chunk(file));
}

fn attach_both(id: &str, both: &[(Block, File)]) -> Wire {
    let (blocks, files) = both.iter().cloned().unzip();
    posting("general", id, blocks, files)
}

fn here(chain: &MockChain, id: &str) -> Vec<Attachment> {
    attachments(&by_id(chain, &copy_id(LINK, id)))
}

pub(super) fn standing(chain: &MockChain) -> Vec<String> {
    let asked = files::Query::Find {
        prefix: "/chat/".into(),
        at: None,
        page: files::PageRequest {
            after: None,
            limit: None,
        },
    };
    let files::Reply::Listing { entries, .. } = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!("Find answers a listing");
    };
    (entries.items.into_iter())
        .filter(|entry| matches!(entry.node, files::Node::File { .. }))
        .map(|entry| entry.path)
        .collect()
}

fn paths(attached: &[Attachment]) -> Vec<String> {
    attached.iter().map(|file| file.path.clone()).collect()
}

#[test]
fn a_message_deleted_there_or_here_takes_its_file_out_here() {
    let chain = beside_files();
    let picture = their_file();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    received(&chain, &picture.1, PICTURE);
    assert_eq!(standing(&chain), paths(&here(&chain, "p1")));
    assert_eq!(standing(&chain).len(), 1);
    spoken(&chain, &delete("p1")).unwrap();
    assert!(by_id(&chain, &copy_id(LINK, "p1")).deleted);
    assert!(standing(&chain).is_empty());

    spoken(&chain, &attach("p2", &picture)).unwrap();
    received(&chain, &picture.1, PICTURE);
    assert_eq!(standing(&chain).len(), 1);
    let by_the_rooms_owner = Op::DeleteMessage {
        channel_id: "general".into(),
        seq: by_id(&chain, &copy_id(LINK, "p2")).seq,
    };
    chain
        .submit(signed(ADA), crate::PROGRAM, &by_the_rooms_owner)
        .unwrap();
    assert!(standing(&chain).is_empty());
}

#[test]
fn a_file_two_messages_attach_stays_for_the_one_left() {
    let chain = beside_files();
    let picture = their_file();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    received(&chain, &picture.1, PICTURE);
    spoken(&chain, &attach("p2", &picture)).unwrap();
    let left = paths(&here(&chain, "p2"));
    assert!(copied_under(&left[0], "general", &copy_id(LINK, "p2")));
    assert_eq!(standing(&chain).len(), 2);
    spoken(&chain, &delete("p1")).unwrap();
    assert_eq!(standing(&chain), left);
}

#[test]
fn an_edit_takes_out_what_it_drops_and_puts_back_what_a_later_one_names_again() {
    let chain = beside_files();
    let picture = their_file();
    let (block, file) = picture.clone();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    received(&chain, &file, PICTURE);
    let path = paths(&here(&chain, "p1"));

    let folded = Block::Details {
        summary: vec![Span::plain("the picture")],
        blocks: vec![block.clone()],
    };
    spoken(&chain, &edit("p1", vec![folded], vec![file.clone()])).unwrap();
    assert_eq!(standing(&chain), path);

    spoken(&chain, &edit_to_text("p1", "no picture")).unwrap();
    assert!(standing(&chain).is_empty());

    spoken(&chain, &edit("p1", vec![block], vec![file.clone()])).unwrap();
    received(&chain, &file, PICTURE);
    assert_eq!(paths(&here(&chain, "p1")), path);
    assert_eq!(standing(&chain), path);
}

#[test]
fn a_file_dropped_and_named_again_by_writes_that_waited_together_stays() {
    let chain = beside_files();
    let picture = their_file();
    let (block, file) = picture.clone();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    spoken(&chain, &edit_to_text("p1", "no picture")).unwrap();
    let again = edit("p1", vec![block], vec![file.clone()]);
    spoken(&chain, &again).unwrap();
    received(&chain, &file, PICTURE);
    let named = paths(&here(&chain, "p1"));
    assert!(copied_under(&named[0], "general", &copy_id(LINK, "p1")));
    assert_eq!(standing(&chain), named);
    spoken(&chain, &edit_to_text("p1", "no picture after all")).unwrap();
    assert!(standing(&chain).is_empty());
}

#[test]
fn a_write_refused_in_the_end_leaves_no_file() {
    let chain = beside_files();
    let picture = their_file();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    let archive = Op::SetChannelArchived {
        channel_id: "general".into(),
        archived: true,
    };
    chain.submit(signed(ADA), crate::PROGRAM, &archive).unwrap();
    received(&chain, &picture.1, PICTURE);
    assert!(!held(&chain, &copy_id(LINK, "p1")));
    assert!(standing(&chain).is_empty());
}

#[test]
fn a_file_stays_where_chat_cannot_read_what_became_of_its_message() {
    let posted = Did::Posted {
        thread: None,
        blocks: Open::carried(vec![1, 0, 0, 0, 250, 7]),
        notice: false,
        mentions: Vec::new(),
    };
    for told in [posted.into(), Open::carried(vec![250, 7])] {
        TOLD.with(|kept| kept.replace(Some(told)));
        let mut chain = beside_files();
        let picture = their_file();
        spoken(&chain, &attach("p1", &picture)).unwrap();
        chain.seat::<NewerConversations>(conversations::PROGRAM);
        received(&chain, &picture.1, PICTURE);
        assert_eq!(standing(&chain).len(), 1);
    }
}

#[test]
fn a_write_about_a_message_lands_after_those_that_came_before_it_about_that_message() {
    let chain = beside_files();
    let picture = their_file();
    let (dusk_block, dusk) = file_at("/chat/lobby/r1/dusk.png", [0x34; 32], DUSK);
    spoken(&chain, &attach("p1", &picture)).unwrap();
    let reply = Wire::Post {
        room: "general".into(),
        message_id: "r1".into(),
        thread: Some(Named::There("p1".into())),
        blocks: vec![Block::paragraph("nice")],
        files: Vec::new(),
    };
    spoken(&chain, &reply).unwrap();
    spoken(&chain, &edit("r1", vec![dusk_block], vec![dusk.clone()])).unwrap();
    received(&chain, &picture.1, PICTURE);
    assert!(held(&chain, &copy_id(LINK, "r1")));

    spoken(&chain, &edit_to_text("r1", "the last word")).unwrap();
    received(&chain, &dusk, DUSK);
    let last = by_id(&chain, &copy_id(LINK, "r1"));
    assert_eq!(last.blocks, [Block::paragraph("the last word")]);
    assert_eq!(standing(&chain), paths(&here(&chain, "p1")));
}

#[test]
fn however_many_writes_wait_on_one_file_they_all_land_with_it() {
    let chain = beside_files();
    let picture = their_file();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    let many = 2 * ::program::MAX_DEPTH;
    for at in 0..many {
        spoken(&chain, &edit_to_text("p1", &format!("edit {at}"))).unwrap();
    }
    received(&chain, &picture.1, PICTURE);
    let last = by_id(&chain, &copy_id(LINK, "p1"));
    assert_eq!(
        last.blocks,
        [Block::paragraph(format!("edit {}", many - 1))]
    );
    assert!(standing(&chain).is_empty());
}

#[test]
fn a_file_someone_wrote_over_is_left_to_them() {
    CHAT_HAS_A_ROOT.with(|root| root.set(false));
    let chain = beside_files();
    let picture = their_file();
    spoken(&chain, &attach("p1", &picture)).unwrap();
    received(&chain, &picture.1, PICTURE);
    let copy = here(&chain, "p1").remove(0);
    let chunk = chain.put_blob(files::CHUNK, DUSK.to_vec()).unwrap();
    let over = files::Op::Commit {
        base: Some(BlobId::Sha256(copy.snapshot)),
        message: "mine now".into(),
        changes: vec![files::Change::Put {
            path: copy.path.clone(),
            exec: false,
            meta: BTreeMap::new(),
            content: files::Content::Chunks {
                size: DUSK.len() as u64,
                chunks: vec![chunk],
            },
        }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &over).unwrap();
    spoken(&chain, &delete("p1")).unwrap();
    assert!(by_id(&chain, &copy_id(LINK, "p1")).deleted);
    assert_eq!(standing(&chain), [copy.path]);
}

#[test]
fn what_came_for_a_write_stays_until_all_of_it_came_and_goes_with_its_message() {
    let chain = beside_files();
    let both = [
        their_file(),
        file_at("/chat/lobby/p1/dusk.png", [0x34; 32], DUSK),
    ];
    let [(_, picture), (_, dusk)] = &both;
    spoken(&chain, &attach_both("p1", &both)).unwrap();
    received_and_let_go(&chain, picture, PICTURE);
    assert!(standing(&chain).is_empty());
    assert!(chain.keeps_blob(&chunk(picture)));
    received_and_let_go(&chain, dusk, DUSK);
    assert_eq!(standing(&chain).len(), 2);

    spoken(&chain, &delete("p1")).unwrap();
    assert!(standing(&chain).is_empty());
    assert!(!chain.keeps_blob(&chunk(picture)));
    assert!(!chain.keeps_blob(&chunk(dusk)));
}

#[test]
fn what_was_here_for_another_message_stays_for_a_write_that_waits_for_the_rest() {
    let chain = beside_files();
    let both = [
        their_file(),
        file_at("/chat/lobby/p2/dusk.png", [0x34; 32], DUSK),
    ];
    let [(_, picture), (_, dusk)] = &both;
    spoken(&chain, &attach("p1", &both[0])).unwrap();
    received_and_let_go(&chain, picture, PICTURE);
    spoken(&chain, &attach_both("p2", &both)).unwrap();
    spoken(&chain, &delete("p1")).unwrap();
    assert!(standing(&chain).is_empty());
    received_and_let_go(&chain, dusk, DUSK);
    assert_eq!(standing(&chain).len(), 2);
    let named = paths(&here(&chain, "p2"));
    assert!(named.iter().all(|path| standing(&chain).contains(path)));
}

#[test]
fn what_came_of_a_file_whose_rest_was_lost_goes_as_the_write_lands() {
    let chain = beside_files();
    let (block, mut file) = their_file();
    let lost = chunk_of(DUSK);
    file.size += lost.len;
    file.chunks.push(lost.clone());
    let attaching = posting("general", "p1", vec![block], vec![file.clone()]);
    spoken(&chain, &attaching).unwrap();
    received_and_let_go(&chain, &file, PICTURE);
    assert!(chain.keeps_blob(&chunk(&file)));
    let why = "the other network holds it no more".to_owned();
    fetched(&chain, &lost, role::Carrying::Failed { why }).unwrap();
    assert!(held(&chain, &copy_id(LINK, "p1")));
    assert!(standing(&chain).is_empty());
    assert!(!chain.keeps_blob(&chunk(&file)));
}

fn kept_as_earlier_builds_did(chain: &MockChain) {
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    for (key, copy) in COPIES.all(&ctx).unwrap() {
        COPIES.remove(&ctx, &key);
        COPIES_ALL_SHARED.put(&ctx, &key.1, &(copy.path, copy.snapshot));
    }
}

#[test]
fn an_upgrade_takes_out_the_files_deleted_messages_left_and_gives_the_rest_to_theirs() {
    let chain = beside_files();
    let picture = their_file();
    let dusk = file_at("/chat/lobby/p2/dusk.png", [0x34; 32], DUSK);
    spoken(&chain, &attach("p1", &picture)).unwrap();
    received(&chain, &picture.1, PICTURE);
    spoken(&chain, &attach("p2", &dusk)).unwrap();
    received(&chain, &dusk.1, DUSK);
    kept_as_earlier_builds_did(&chain);
    spoken(&chain, &delete("p1")).unwrap();
    assert_eq!(standing(&chain).len(), 2);

    let older = BlobId::Sha256([1; 32]);
    chain.upgrade(crate::PROGRAM, older).unwrap();
    for _ in 0..12 {
        chain
            .submit(signed(ADA), crate::PROGRAM, &Op::CarryOn)
            .unwrap();
    }
    assert_eq!(standing(&chain), paths(&here(&chain, "p2")));
    spoken(&chain, &delete("p2")).unwrap();
    assert!(standing(&chain).is_empty());
}
