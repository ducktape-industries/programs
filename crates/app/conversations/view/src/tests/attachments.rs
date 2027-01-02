//! A file a message carries: read once, and kept when its conversation closes, since its path
//! and snapshot name bytes that never change.
use super::*;
use files_trait::BlobId;
use view::methods::{BlobGet, FileShrink, ShrinkPicture};
use view::testing::laid::laid;
use view::wire;

const SNAPSHOT: [u8; 32] = [5; 32];
const OBJECT: [u8; 32] = [6; 32];
const CHUNK: [u8; 32] = [9; 32];
const TAPE: &str = "/chat/general/m4/tape.png";

pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(13u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

pub(super) fn kept_in(chunk: [u8; 32]) -> files_trait::Held {
    files_trait::Held {
        size: 3,
        meta: Default::default(),
        sealed: false,
        pieces: vec![files_trait::Piece {
            blob: BlobId::Sha256(chunk),
            len: 3,
        }],
    }
}

pub(super) fn blob_id(id: &[u8; 32]) -> String {
    format!("sha256:{}", abi::hex(&id[..]))
}

pub(super) fn files_reply(query: files_trait::Query) -> files_trait::Reply {
    match query {
        files_trait::Query::Stat { path, .. } => stat(path, OBJECT),
        files_trait::Query::Held { .. } => files_trait::Reply::Held(Some(kept_in(CHUNK))),
        files_trait::Query::Begins { .. } => begins(png(96, 96)),
        query => panic!("unexpected files query: {query:?}"),
    }
}

/// What files says a file begins with, where that is all of it.
pub(super) fn begins(bytes: Vec<u8>) -> files_trait::Reply {
    files_trait::Reply::Contents(files_trait::Contents {
        snapshot: files_trait::Snapshot::named(BlobId::Sha256(SNAPSHOT)),
        bytes,
        ends: true,
    })
}

/// Files whose every file begins as `bytes` do.
fn files_begin_as(cx: &TestAppContext, bytes: Vec<u8>) {
    cx.host()
        .handle::<Ask<files_trait::Asked>>(move |query| match query {
            files_trait::Query::Begins { .. } => Ok(begins(bytes.clone())),
            query => Ok(files_reply(query)),
        });
}

/// Files that let go of every snapshot a message names, so that a picture's sides are read off its first
/// chunk, and none is drawn before that came.
fn files_let_go(cx: &TestAppContext) {
    cx.host()
        .handle::<Ask<files_trait::Asked>>(|query| match query {
            files_trait::Query::Begins { .. } => Err(let_go()),
            query => Ok(files_reply(query)),
        });
}

/// What files says of a snapshot it let go of.
pub(super) fn let_go() -> view::host::Error {
    view::host::Error::new(program::code::NOT_FOUND, "pruned")
}

pub(super) fn stat(path: String, object: [u8; 32]) -> files_trait::Reply {
    let node = files_trait::Node::File {
        file: BlobId::Sha256(object),
        size: 3,
        exec: false,
    };
    files_trait::Reply::Stood(files_trait::Stood {
        snapshot: Some(files_trait::Snapshot::named(BlobId::Sha256(SNAPSHOT))),
        entry: Some(files_trait::EntryInfo {
            path,
            node,
            meta: Default::default(),
        }),
    })
}

/// Conversations' own folder in files, which this account has none of.
pub(super) fn no_folder(cx: &TestAppContext) {
    cx.host().handle::<Ask<files::Files>>(|asked| match asked {
        files::Query::ProgramPersonalOf { .. } => Ok(files::Reply::PersonalFolder(None)),
        query => panic!("unexpected files query: {query:?}"),
    });
}

pub(super) fn files_host(cx: &mut TestAppContext) {
    no_folder(cx);
    cx.host()
        .handle::<Ask<files_trait::Asked>>(|query| Ok(files_reply(query)));
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    cx.host()
        .handle::<FileShrink>(|_| Ok(vec![[40, 90, 160, 255], [20, 30, 60, 255]]));
}

fn tape() -> conversations::message::Attachment {
    conversations::message::Attachment {
        path: TAPE.into(),
        snapshot: SNAPSHOT,
        name: "tape.png".into(),
        size: 3,
        content_type: "image/png".into(),
    }
}

pub(super) fn picture_at(path: String) -> conversations::message::Attachment {
    conversations::message::Attachment { path, ..tape() }
}

fn with_a_picture() -> Vec<MsgRow> {
    let picture = conversations::Block::Attachment(tape());
    let mut held = rows();
    held.push(MsgRow {
        blocks: vec![picture],
        ..row(4, 8, "")
    });
    held
}

pub(super) fn elsewhere() -> Address {
    Address::of_root_key("ducktape-industries/pages page 7\0block:6").expect("a block's address")
}

pub(super) fn go(cx: &mut TestAppContext, view: &Entity<Conversation>, to: &Address) {
    let route = conversations::link::path(to, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let open = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
    assert_eq!(open, Some(to.place_key()));
}

fn drawn(view: &Entity<Conversation>) -> bool {
    view.read(|chat| {
        let key = (TAPE.to_owned(), SNAPSHOT);
        chat.files()
            .shown
            .get(&key)
            .is_some_and(|shown| shown.picture.is_some())
    })
}

fn stats(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<files_trait::Asked>>();
    asked
        .iter()
        .filter(|query| matches!(query, files_trait::Query::Stat { .. }))
        .count()
}

fn opened_with_a_picture() -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    open_on(talk, files_host)
}

#[test]
fn a_picture_in_words_the_embedder_supplies_is_read_as_one_posted_here_is() {
    use conversations::frame::{Piece, Row, Rows};
    let (mut cx, view, _talk) = open_on(Talk::new(), files_host);
    assert!(!drawn(&view));
    let asked = Row {
        key: "asked".into(),
        actors: vec![7],
        pieces: vec![Piece::Said("tape.png".into())],
        blocks: vec![conversations::Block::Attachment(tape())],
        ..Row::default()
    };
    let rows = Rows {
        items: vec![asked],
        ..Rows::default()
    };
    super::said_alone::supplied(&mut cx, rows);
    assert!(drawn(&view));
}

#[test]
fn a_file_said_to_be_a_picture_that_holds_none_ends_its_read_as_no_picture() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (cx, view, _talk) = open_on(talk, |cx| {
        files_begin_as(cx, b"a tape's notes, no picture".to_vec());
    });
    view.read(|chat| assert_eq!(chat.files().tile(&tape()), crate::attach::Tile::NoPicture));
    assert!(cx.host().requests::<BlobGet>().is_empty());
}

#[test]
fn a_room_of_pictures_has_every_tile_in_its_shape_and_reads_no_byte_of_any() {
    let pictures = || (0..20).map(|at| picture_at(format!("/chat/general/m4/{at}.png")));
    let (cx, view, _) = open_on(carrying(pictures().collect()), |cx| {
        files_host(cx);
        files_begin_as(cx, png(480, 320));
    });
    view.read(|chat| {
        for file in pictures() {
            let picture = chat.files().picture(&file).expect("its sides are known");
            assert_eq!(picture.size, (480, 320));
            assert_eq!(picture.blobs, [blob_id(&CHUNK)]);
        }
    });
    assert!(cx.host().requests::<BlobGet>().is_empty());
    let asked = cx.host().requests::<Ask<files_trait::Asked>>();
    let begun = asked.iter().filter_map(|query| match query {
        files_trait::Query::Begins { len, .. } => Some(*len),
        _ => None,
    });
    let begun: Vec<u64> = begun.collect();
    assert_eq!(begun.len(), 20, "each once");
    assert!(begun.iter().all(|len| *len <= 4096), "{begun:?}");
}

#[test]
fn a_picture_whose_first_bytes_end_before_its_sides_has_them_read_off_its_first_chunk() {
    let (cx, view, _) = open_on(carrying(vec![tape()]), |cx| {
        files_host(cx);
        cx.host()
            .handle::<Ask<files_trait::Asked>>(|query| match query {
                files_trait::Query::Begins { .. } => {
                    let mut contents = begins(png(96, 96)[..20].to_vec());
                    if let files_trait::Reply::Contents(contents) = &mut contents {
                        contents.ends = false;
                    }
                    Ok(contents)
                }
                query => Ok(files_reply(query)),
            });
    });
    assert!(drawn(&view));
    assert_eq!(cx.host().requests::<BlobGet>(), [blob_id(&CHUNK)]);
}

#[test]
fn a_picture_not_known_yet_holds_the_place_of_one_and_not_of_a_file() {
    for coming in [tape(), clip()] {
        let (mut cx, view, _) = open_on(carrying(vec![coming.clone()]), |cx| {
            files_host(cx);
            cx.host()
                .handle_or_hold::<Ask<files_trait::Asked>>(|_| None);
        });
        let tall = |cx: &TestAppContext| {
            let row = laid(cx.node("chat-message-m4-row"), cx.styles(), 1100.);
            row.place(CARD).expect("its place").height()
        };
        let before = tall(&cx);
        assert!(before >= 240., "{before}: {}", coming.name);
        cx.host()
            .handle::<Ask<files_trait::Asked>>(|query| match query {
                files_trait::Query::Begins { .. } => Ok(begins(png(360, 240))),
                query => Ok(files_reply(query)),
            });
        cx.host().answer_held::<Ask<files_trait::Asked>>();
        cx.run_until_parked();
        assert!(view.read(|chat| chat.files().unread(&coming).is_none()));
        assert_eq!(tall(&cx), before, "{}", coming.name);
    }
}

#[test]
fn a_picture_read_once_is_drawn_again_with_no_read_when_its_conversation_opens_again() {
    let (mut cx, view, talk) = opened_with_a_picture();
    assert!(drawn(&view));
    let (blobs_read, files_read) = (cx.host().requests::<BlobGet>().len(), stats(&cx));
    *talk.rows.borrow_mut() = rows();
    go(&mut cx, &view, &elsewhere());
    *talk.rows.borrow_mut() = with_a_picture();
    go(&mut cx, &view, &at());
    assert!(drawn(&view), "drawn from what the view read before");
    assert_eq!(
        cx.host().requests::<BlobGet>().len(),
        blobs_read,
        "no blob read again"
    );
    assert_eq!(stats(&cx), files_read, "no file asked of again");
}

#[test]
fn a_picture_read_once_is_in_the_first_picture_of_new_code() {
    let (mut cx, view, _talk) = opened_with_a_picture();
    assert!(drawn(&view));
    let blobs_read = cx.host().requests::<BlobGet>().len();
    let state = cx.snapshot().expect("the view hands its state over");
    let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
    assert!(drawn(&view));
    cx.run_until_parked();
    assert!(drawn(&view));
    assert_eq!(cx.host().requests::<BlobGet>().len(), blobs_read);
}

#[test]
fn a_thread_frame_reads_the_picture_and_the_proposal_its_root_carries() {
    let proposal = conversations::message::Attachment {
        path: "/chat/general/m1/op.json".into(),
        content_type: crate::proposals::OP_FILE.into(),
        ..tape()
    };
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = vec![
        conversations::Block::Attachment(tape()),
        conversations::Block::Attachment(proposal),
    ];
    let (cx, view, _) = super::back::thread_frame(talk, files_host);
    assert!(drawn(&view));
    assert!(
        cx.has_text(&crate::words::PROPOSAL_NOT_TEXT),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_picture_whose_read_is_out_when_its_conversation_closes_is_read_again_when_it_opens() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (mut cx, view, talk) = open_on(talk, |cx| {
        files_host(cx);
        files_let_go(cx);
        cx.host().never::<BlobGet>();
    });
    let key = (TAPE.to_owned(), SNAPSHOT);
    let chunks_known = view.read(|chat| {
        chat.files()
            .shown
            .get(&key)
            .is_some_and(|shown| shown.chunks.is_some())
    });
    assert!(
        chunks_known,
        "its chunks are known while its picture is read"
    );
    assert!(!drawn(&view));
    *talk.rows.borrow_mut() = rows();
    go(&mut cx, &view, &elsewhere());
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    *talk.rows.borrow_mut() = with_a_picture();
    go(&mut cx, &view, &at());
    assert!(drawn(&view), "read again and drawn");
}

#[test]
fn a_picture_that_lands_draws_the_messages_and_not_the_composer() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (mut cx, view, _) = open_on(talk, |cx| {
        files_host(cx);
        files_let_go(cx);
        cx.host().never::<BlobGet>();
    });
    cx.memo_checks(false);
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    assert!(drawn(&view));
    assert_eq!(rows_lowered(&mut cx), ["chat-message-m4-drawn"]);
    let composer = format!("draft-{}/box", place());
    assert!(
        !cx.memos_lowered().contains(&composer),
        "{:?}",
        cx.memos_lowered()
    );
}

#[test]
fn a_picture_zoomed_in_the_gallery_draws_no_message_behind_it() {
    let (mut cx, view, _) = opened_with_a_picture();
    cx.update(&view, |chat, _, cx| {
        chat.open_gallery("post".into(), vec![tape()], 0, None, cx);
    });
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (500., 50.), (64., 64.));
    cx.run_until_parked();
    assert!(cx.has_text("1×"));
    cx.memo_checks(false);
    cx.simulate_click("gallery/grow");
    cx.run_until_parked();
    assert!(!cx.has_text("1×"), "{:?}", cx.texts());
    assert!(cx.heard().iter().any(|said| said.starts_with("Zoom ")));
    let lowered = cx.memos_lowered();
    assert!(!lowered.iter().any(|memo| memo.starts_with("chat-timeline")));
    assert_eq!(rows_lowered(&mut cx), [""; 0]);
}

fn zip_of(names: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut entries = Vec::new();
    for name in names {
        let at = bytes.len() as u32;
        let len = name.len() as u16;
        bytes.extend([0x50, 0x4b, 0x03, 0x04]);
        bytes.extend([0; 22]);
        bytes.extend(len.to_le_bytes());
        bytes.extend(0u16.to_le_bytes());
        bytes.extend(name.as_bytes());
        entries.extend([0x50, 0x4b, 0x01, 0x02]);
        entries.extend([0; 24]);
        entries.extend(len.to_le_bytes());
        entries.extend([0; 12]);
        entries.extend(at.to_le_bytes());
        entries.extend(name.as_bytes());
    }
    let offset = bytes.len() as u32;
    let size = entries.len() as u32;
    let count = names.len() as u16;
    bytes.extend(entries);
    bytes.extend([0x50, 0x4b, 0x05, 0x06]);
    bytes.extend([0; 4]);
    bytes.extend(count.to_le_bytes());
    bytes.extend(count.to_le_bytes());
    bytes.extend(size.to_le_bytes());
    bytes.extend(offset.to_le_bytes());
    bytes.extend(0u16.to_le_bytes());
    bytes
}

#[test]
fn a_zip_holding_an_index_page_is_read_by_its_chunks_and_draws_a_site() {
    const SITE: &str = "/chat/general/m4/site.zip";
    let site = zip_of(&["index.html", "assets/app.js"]);
    let (object, chunk) = ([21; 32], [22; 32]);
    let (size, kept) = (site.len() as u64, site.clone());
    let zip = conversations::Block::Attachment(conversations::message::Attachment {
        path: SITE.into(),
        snapshot: SNAPSHOT,
        name: "site.zip".into(),
        size: site.len() as u64,
        content_type: "application/zip".into(),
    });
    let talk = Talk::new();
    let mut with_a_zip = rows();
    with_a_zip.push(MsgRow {
        blocks: vec![zip],
        ..row(4, 8, "")
    });
    *talk.rows.borrow_mut() = with_a_zip;
    let (_cx, view, _) = open_on(talk, move |cx| {
        cx.host()
            .handle::<Ask<files_trait::Asked>>(move |query| match query {
                files_trait::Query::Stat { path, .. } => Ok(stat(path, object)),
                files_trait::Query::Held { .. } => {
                    Ok(files_trait::Reply::Held(Some(files_trait::Held {
                        size,
                        meta: Default::default(),
                        sealed: false,
                        pieces: vec![files_trait::Piece {
                            blob: BlobId::Sha256(chunk),
                            len: size,
                        }],
                    })))
                }
                query => panic!("unexpected files query: {query:?}"),
            });
        cx.host()
            .handle::<BlobGet>(move |id| Ok((id == blob_id(&chunk)).then(|| kept.clone())));
    });
    let key = (SITE.to_owned(), SNAPSHOT);
    let drawn_as_a_site =
        view.read(|chat| chat.files().shown.get(&key).is_some_and(|shown| shown.site));
    assert!(drawn_as_a_site);
}

fn asked_for(cx: &TestAppContext) -> Vec<(String, [u8; 32])> {
    cx.host()
        .requests::<Ask<conversations::Conversations>>()
        .into_iter()
        .filter_map(|query| match query {
            conversations::Query::Attached { path, snapshot } => Some((path, snapshot)),
            _ => None,
        })
        .collect()
}

#[test]
fn reopening_reads_the_held_object_without_asking_where_it_is_and_every_other_file_anew() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let answering = talk.clone();
    let (first, view, talk) = open_on(talk, |cx| {
        files_host(cx);
        cx.host()
            .handle::<Ask<conversations::Conversations>>(move |query| match query {
                conversations::Query::Attached { .. } => {
                    Ok(conversations::Reply::Attached(Some(BlobId::Sha256(OBJECT))))
                }
                query => Ok(answering.answer(query)),
            });
    });
    assert_eq!(asked_for(&first), [(TAPE.into(), SNAPSHOT)]);
    assert_eq!(stats(&first), 0);
    assert!(drawn(&view));
    drop(view);
    let mut elsewhere = tape();
    elsewhere.path = "/shared/tape.png".into();
    let mut changed = tape();
    changed.snapshot = [8; 32];
    talk.rows.borrow_mut().last_mut().unwrap().blocks =
        [elsewhere.clone(), changed.clone(), tape()]
            .into_iter()
            .map(conversations::Block::Attachment)
            .collect();
    let (reopened, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        files_host(cx);
        cx.host().handle::<Ask<files_trait::Asked>>(|query| {
            Ok(match query {
                files_trait::Query::Stat { at, .. } => {
                    files_trait::Reply::Stood(files_trait::Stood {
                        snapshot: at,
                        entry: None,
                    })
                }
                query => files_reply(query),
            })
        });
    });
    assert!(drawn(&view));
    assert_eq!(stats(&reopened), 2);
    let asked = asked_for(&reopened);
    assert_eq!(asked.len(), 2);
    for file in [&elsewhere, &changed] {
        assert!(asked.contains(&(file.path.clone(), file.snapshot)));
        view.read(|chat| assert_eq!(chat.files().tile(file), crate::attach::Tile::Missing));
    }
}

#[test]
fn a_picture_located_once_is_in_its_place_in_the_next_run_with_nothing_asked() {
    let (first, view, talk) = opened_with_a_picture();
    assert_eq!(stats(&first), 1);
    assert!(drawn(&view));
    let (next, view, talk) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        files_host(cx);
        cx.host().never::<Ask<files_trait::Asked>>();
    });
    assert!(asked_for(&next).is_empty());
    assert!(next.host().requests::<Ask<files_trait::Asked>>().is_empty());
    assert!(next.host().requests::<BlobGet>().is_empty());
    assert!(drawn(&view));
    let (other, view, _) = open_on(talk, files_host);
    assert_eq!(stats(&other), 1);
    assert!(drawn(&view));
}

#[test]
fn a_pruned_snapshots_head_fallback_does_not_become_its_identity() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (first, view, talk) = open_on(talk, |cx| {
        files_host(cx);
        cx.host()
            .handle::<Ask<files_trait::Asked>>(|query| match query {
                files_trait::Query::Stat { at: Some(_), .. }
                | files_trait::Query::Begins { .. } => {
                    Err(view::host::Error::new(program::code::NOT_FOUND, "pruned"))
                }
                files_trait::Query::Stands { path } => Ok(at_the_head(path, true)),
                query => Ok(files_reply(query)),
            });
    });
    assert!(drawn(&view));
    assert_eq!(stats(&first), 1);
    let (next, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        files_host(cx);
    });
    assert_eq!(stats(&next), 1);
    assert!(drawn(&view));
}

#[test]
fn a_wrapped_file_is_not_remembered_across_reader_checks() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (first, _, talk) = open_on(talk, |cx| {
        files_host(cx);
        cx.host().handle::<Ask<files_trait::Asked>>(|query| {
            Ok(match query {
                files_trait::Query::Held { .. } => {
                    files_trait::Reply::Held(Some(files_trait::Held {
                        sealed: true,
                        ..kept_in(CHUNK)
                    }))
                }
                files_trait::Query::Begins { .. } => begins(vec![7; 40]),
                query => files_reply(query),
            })
        });
        cx.host().handle::<BlobGet>(|_| Ok(None));
    });
    let (next, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        no_folder(cx);
        cx.host().never::<Ask<files_trait::Asked>>();
    });
    assert_eq!(stats(&next), 1);
    assert!(next.host().requests::<BlobGet>().is_empty());
    assert!(!drawn(&view));
}

#[test]
fn two_versions_of_the_same_name_reopen_with_their_own_chunks() {
    let talk = Talk::new();
    let mut changed = tape();
    changed.snapshot = [8; 32];
    let pictures = [tape(), changed];
    talk.rows.borrow_mut().push(MsgRow {
        blocks: pictures
            .iter()
            .cloned()
            .map(conversations::Block::Attachment)
            .collect(),
        ..row(4, 8, "")
    });
    let objects = |cx: &mut TestAppContext| {
        files_host(cx);
        cx.host().handle::<Ask<files_trait::Asked>>(|query| {
            Ok(match query {
                files_trait::Query::Held { file, .. } if file == BlobId::Sha256([7; 32]) => {
                    files_trait::Reply::Held(Some(kept_in([10; 32])))
                }
                query => files_reply(query),
            })
        });
    };
    let answering = talk.clone();
    let (first, _, talk) = open_on(talk, |cx| {
        objects(cx);
        cx.host()
            .handle::<Ask<conversations::Conversations>>(move |query| match query {
                conversations::Query::Attached { snapshot, .. } => {
                    let id = if snapshot == SNAPSHOT {
                        OBJECT
                    } else {
                        [7; 32]
                    };
                    Ok(conversations::Reply::Attached(Some(BlobId::Sha256(id))))
                }
                query => Ok(answering.answer(query)),
            });
    });
    let (next, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        objects(cx);
    });
    assert!(asked_for(&next).is_empty());
    assert_eq!(stats(&next), 0);
    for (file, chunk) in pictures.iter().zip([CHUNK, [10; 32]]) {
        let picture = view.read(|chat| chat.files().picture(file)).unwrap();
        assert_eq!(picture.blobs, [blob_id(&chunk)]);
    }
}

fn at_the_head(path: String, stands: bool) -> files_trait::Reply {
    let entry = files_trait::EntryInfo {
        path,
        node: files_trait::Node::File {
            file: BlobId::Sha256(OBJECT),
            size: 3,
            exec: false,
        },
        meta: Default::default(),
    };
    files_trait::Reply::Stood(files_trait::Stood {
        snapshot: None,
        entry: stands.then_some(entry),
    })
}

#[test]
fn a_file_not_there_yet_is_drawn_once_its_path_holds_one_and_no_other_commit_draws() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let stands = Rc::new(std::cell::Cell::new(false));
    let there = stands.clone();
    let (mut cx, view, _) = open_on(talk, |cx| {
        files_host(cx);
        cx.host()
            .handle::<Ask<files_trait::Asked>>(move |query| match query {
                files_trait::Query::Stat { .. } => {
                    Err(view::host::Error::new(program::code::NOT_FOUND, "pruned"))
                }
                files_trait::Query::Stands { path } => Ok(at_the_head(path, there.get())),
                query => Ok(files_reply(query)),
            });
    });
    view.read(|chat| assert_eq!(chat.files().tile(&tape()), crate::attach::Tile::Missing));
    let (renders, asked) = (
        cx.renders(),
        cx.host().requests::<Ask<files_trait::Asked>>().len(),
    );
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(cx.renders(), renders, "a commit elsewhere draws nothing");
    assert_eq!(
        cx.host().requests::<Ask<files_trait::Asked>>().len(),
        asked,
        "and asks nothing"
    );
    stands.set(true);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(drawn(&view));
}

#[test]
fn a_picture_whose_bytes_never_came_is_read_again_once_the_connection_is_back() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (mut cx, view, _) = open_on(talk, |cx| {
        files_host(cx);
        files_let_go(cx);
        cx.host().handle::<BlobGet>(|_| Ok(None));
    });
    view.read(|chat| assert_eq!(chat.files().tile(&tape()), crate::attach::Tile::Failed));
    cx.host().handle::<BlobGet>(|_| Ok(Some(png(96, 96))));
    for connected in [false, true] {
        cx.host().stream::<HostSession>().send(Session {
            connected,
            ..session()
        });
        cx.run_until_parked();
    }
    assert!(drawn(&view));
}

#[test]
fn picture_keys_and_pinch_share_the_open_modal_and_never_step_while_zoomed() {
    use view::wire::gpui::{PinchEvent, TouchPhase, point, px};
    for count in [1, 2] {
        let (mut cx, view, _) = opened_with_a_picture();
        let reads = cx.host().requests::<BlobGet>().len();
        let open = |cx: &mut TestAppContext| {
            cx.update(&view, |chat, _, cx| {
                chat.open_gallery("post".into(), vec![tape(); count], 0, None, cx);
            });
            cx.run_until_parked();
            cx.simulate_bounds("gallery/room", (500., 50.), (64., 64.));
            cx.run_until_parked();
            assert!(cx.has_text("1×"));
        };
        open(&mut cx);
        assert_eq!(cx.find("gallery/next").is_some(), count > 1);
        assert_eq!(cx.find("chat-picture/open").is_some(), count == 1);
        cx.simulate_pinch(
            "gallery/stage",
            PinchEvent {
                position: point(px(532.), px(82.)),
                delta: 1.,
                modifiers: Default::default(),
                phase: TouchPhase::Started,
            },
        );
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_focus("gallery");
        cx.simulate_key_down("gallery", "right");
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_key_down("gallery", "0");
        cx.run_until_parked();
        assert!(cx.has_text("1×"));
        cx.simulate_key_down("gallery", "right");
        cx.run_until_parked();
        assert_eq!(cx.has_text("2 / 2"), count > 1);
        cx.simulate_click("gallery/grow");
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_click("gallery/close");
        cx.run_until_parked();
        assert!(cx.find("gallery").is_none());
        open(&mut cx);
        assert_eq!(cx.host().requests::<BlobGet>().len(), reads);
    }
}

#[test]
fn a_picture_opened_whole_takes_its_name_from_the_post_and_gives_it_back() {
    const POSTED: &str = "chat-message-m4-block-0/picture";
    const WHOLE: &str = "gallery/image";
    let shared = |cx: &TestAppContext, key: &str| {
        cx.find(key)?;
        let moves = cx.interactivity(key).motion.as_ref()?.moves.as_ref();
        moves?.name.clone()
    };
    let (mut cx, _, _) = opened_with_a_picture();
    let name = shared(&cx, POSTED);
    assert!(name.is_some());
    assert!(cx.interactivity("chat-message-m4-block-0").consumes_click);
    let covers = |cx: &TestAppContext| {
        let opacity = cx.style("gallery").opacity;
        (opacity != Some(0.), cx.find("gallery/under").is_some())
    };
    cx.simulate_click("chat-message-m4-block-0");
    cx.run_until_parked();
    assert_eq!(covers(&cx), (false, false), "no room for the picture yet");
    assert_eq!(shared(&cx, POSTED), name, "it stays in the post meanwhile");
    assert!(cx.find(WHOLE).is_none());
    cx.simulate_bounds("gallery/room", (500., 50.), (64., 64.));
    cx.run_until_parked();
    assert_eq!(covers(&cx), (true, true));
    assert_eq!(
        (shared(&cx, POSTED), shared(&cx, WHOLE)),
        (None, name.clone())
    );
    cx.simulate_click("gallery/close");
    cx.run_until_parked();
    assert_eq!((shared(&cx, POSTED), shared(&cx, WHOLE)), (name, None));
}

#[test]
fn device_preview_keeps_the_original_files_in_order_and_the_tapped_index() {
    use view::methods::FilePreview;
    let (mut cx, view, _) = opened_with_a_picture();
    cx.host().never::<FilePreview>();
    let mut second = tape();
    second.name = "other.png".into();
    cx.update(&view, |chat, _, cx| {
        chat.preview_gallery(vec![tape(), second], 1, cx);
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<FilePreview>();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].selected, 1);
    assert_eq!(sent[0].files[0].name, "tape.png");
    assert_eq!(sent[0].files[1].name, "other.png");
    assert_eq!(sent[0].files[1].blobs, vec![CHUNK]);
    assert!(cx.find("gallery").is_none());
}

const CLIP: &str = "/chat/general/m4/clip.mp4";

fn clip() -> conversations::message::Attachment {
    conversations::message::Attachment {
        path: CLIP.into(),
        snapshot: SNAPSHOT,
        name: "clip.mp4".into(),
        size: 3,
        content_type: "video/mp4".into(),
    }
}

fn carrying(files: Vec<conversations::message::Attachment>) -> Talk {
    let talk = Talk::new();
    let mut held = rows();
    held.push(MsgRow {
        blocks: files
            .into_iter()
            .map(conversations::Block::Attachment)
            .collect(),
        ..row(4, 8, "")
    });
    *talk.rows.borrow_mut() = held;
    talk
}

fn opened_carrying(
    files: Vec<conversations::message::Attachment>,
) -> (TestAppContext, Entity<Conversation>, Talk) {
    open_on(carrying(files), files_host)
}

fn watched(view: &Entity<Conversation>) -> Option<(String, crate::attach::Place, bool)> {
    view.read(|chat| {
        (chat.files().watching.as_ref()).map(|watching| {
            (
                watching.key.0.clone(),
                watching.at,
                watching.played.stands(),
            )
        })
    })
}

#[test]
fn a_video_in_a_messages_gallery_plays_whole_and_stops_once_the_gallery_steps_off_it() {
    use crate::attach::Place::Gallery;
    let (mut cx, view, _) = opened_carrying(vec![tape(), clip()]);
    assert!(cx.find("chat-message-m4-gallery/1/poster").is_some());
    cx.simulate_click("chat-message-m4-gallery/1");
    cx.run_until_parked();
    assert!(cx.has_text("2 / 2"));
    assert!(cx.find("chat-gallery/video").is_some());
    assert!(cx.find("gallery/grow").is_none());
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
    cx.simulate_click("chat-gallery/screen");
    cx.run_until_parked();
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, true)));
    cx.simulate_click("gallery/previous");
    cx.run_until_parked();
    assert!(cx.has_text("1 / 2"));
    assert!(cx.find("gallery/grow").is_some());
    assert_eq!(watched(&view), None);
    cx.simulate_key_down("gallery", "right");
    cx.run_until_parked();
    assert!(cx.find("chat-gallery/poster").is_some());
    assert_eq!(watched(&view), None);
    cx.simulate_click("chat-gallery/screen");
    cx.run_until_parked();
    assert!(cx.find("chat-gallery/video").is_some());
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
    cx.simulate_click("gallery/close");
    cx.run_until_parked();
    assert!(cx.find("gallery").is_none());
    assert_eq!(watched(&view), None);
}

#[test]
fn a_lone_videos_screen_opens_it_whole_while_its_card_stays_still_and_play_keeps_it_in_place() {
    use crate::attach::Place::{Card, Gallery};
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    let card = "chat-message-m4-block-0";
    cx.simulate_click(&format!("{card}/screen"));
    cx.run_until_parked();
    assert!(cx.find("chat-gallery/video").is_some());
    assert!(cx.find("chat-picture/open").is_some());
    assert!(cx.find(&format!("{card}/poster")).is_some());
    assert!(cx.find(&format!("{card}/video")).is_none());
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
    cx.simulate_click("gallery/close");
    cx.run_until_parked();
    assert_eq!(watched(&view), None);
    cx.simulate_click(&format!("{card}/play"));
    cx.run_until_parked();
    assert!(cx.find(&format!("{card}/video")).is_some());
    assert_eq!(watched(&view), Some((CLIP.into(), Card, false)));
    cx.simulate_click(&format!("{card}/screen"));
    cx.run_until_parked();
    assert!(cx.find("gallery").is_none());
    assert_eq!(watched(&view), Some((CLIP.into(), Card, true)));
}

const CARD: &str = "chat-message-m4-block-0";

fn at_a_second(second: u64) -> view::MediaState {
    view::MediaState {
        status: view::MediaStatus::Live,
        playback: view::Playback::Playing,
        at_ms: second * 1_000,
        length_ms: 8_000,
        ..Default::default()
    }
}

fn asked_of(cx: &TestAppContext, piece: &str) -> (Option<bool>, Vec<wire::PlayCommand>) {
    match cx.node(piece) {
        wire::Node::Image {
            plays: Some(plays), ..
        } => (None, plays.commands.clone()),
        wire::Node::Video {
            paused, commands, ..
        } => (Some(*paused), commands.clone()),
        other => panic!("{piece} does not play: {other:?}"),
    }
}

#[test]
fn a_picture_that_moves_says_how_far_it_is_in_its_message_and_whole_and_one_that_stands_nowhere() {
    let (mut cx, _, _) = open_on(carrying(vec![tape()]), |cx| {
        files_host(cx);
        files_begin_as(cx, png(480, 320));
    });
    let (film, line) = (format!("{CARD}/film"), format!("{CARD}/play/line"));
    assert!(cx.find(&line).is_none());
    cx.simulate_media_state(film.clone(), at_a_second(0));
    assert!(cx.find(&line).is_some());
    let renders = cx.renders();
    cx.simulate_media_state(film.clone(), at_a_second(1));
    assert_eq!(
        cx.renders(),
        renders,
        "a second of it draws no message again"
    );
    cx.simulate_focus(&line);
    cx.simulate_key_down(&line, "end");
    let end = wire::PlayCommand::GoTo { at_ms: 8_000 };
    assert_eq!(asked_of(&cx, &film), (None, vec![end]));
    cx.simulate_key_down(&line, "space");
    assert_eq!(asked_of(&cx, &film), (None, vec![wire::PlayCommand::Hold]));
    cx.simulate_click(CARD);
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (0., 50.), (600., 400.));
    cx.run_until_parked();
    assert!(cx.find("gallery/play/line").is_none());
    cx.simulate_media_state("gallery/picture/0", at_a_second(3));
    assert!(cx.find("gallery/play/line").is_some());
    cx.simulate_media_state("gallery/picture/0", at_a_second(4));
    assert!(
        cx.has_text("0:04") && cx.has_text("0:08"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_picture_in_a_narrow_pane_keeps_its_shape_and_its_line_right_beneath_it() {
    let mut tape = tape();
    (tape.name, tape.content_type) = ("tape.gif".into(), "image/gif".into());
    let (mut cx, _, _) = open_on(carrying(vec![tape]), |cx| {
        files_host(cx);
        files_begin_as(cx, png(480, 240));
    });
    let tall = |cx: &TestAppContext, pane| {
        let row = laid(cx.node("chat-message-m4-row"), cx.styles(), pane);
        let card = row.place("chat-message-m4-card");
        card.expect("a message is drawn").height()
    };
    let before = [1100., 300.].map(|pane| tall(&cx, pane));
    cx.simulate_media_state(format!("{CARD}/film"), at_a_second(0));
    let after = [1100., 300.].map(|pane| tall(&cx, pane));
    assert_eq!(before, after, "no message moves as a line comes");
    for (pane, wide) in [(1100., 360.), (300., 0.)] {
        let row = laid(cx.node("chat-message-m4-row"), cx.styles(), pane);
        let card = row.place("chat-message-m4-card");
        let card = card.expect("a message is drawn");
        let picture = row.pictures().pop().expect("the picture is drawn last");
        let line = row.place(&format!("{CARD}/play/line"));
        let line = line.expect("its line is drawn");
        assert!(picture.width() > 120. && picture.right <= pane);
        assert!(wide == 0. || picture.width() == wide, "{picture:?}");
        let off_its_shape = picture.width() - picture.height() * 2.;
        assert!(
            off_its_shape.abs() < 3.,
            "{pane}: its shape, give or take a pixel: {picture:?}"
        );
        assert_eq!((line.left, line.right), (picture.left, picture.right));
        assert!(line.top < picture.bottom, "{pane}: a hand has room to miss");
        assert!(line.bottom - picture.bottom < 10., "{pane}: {line:?}");
        assert!(
            line.bottom <= card.bottom,
            "{pane}: the next message's ground covers none of it: {line:?} in {card:?}"
        );
    }
}

#[test]
fn what_follows_a_picture_that_moves_stands_right_beneath_it_in_a_pane_of_any_width() {
    let mut tape = tape();
    (tape.name, tape.content_type) = ("tape.gif".into(), "image/gif".into());
    let line = "chat-message-m4-block-1/play/line";
    let mut parted = Vec::new();
    for (touch, full_width, fold) in [
        (false, false, false),
        (false, false, true),
        (false, true, false),
        (false, true, true),
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (true, true, true),
    ] {
        let talk = carrying(vec![]);
        let held = conversations::Block::Attachment(tape.clone());
        let said = |text| row(4, 8, text).blocks;
        let blocks = [said("the takeoff"), vec![held], said("and landed")].concat();
        talk.rows.borrow_mut().last_mut().expect("it").blocks = blocks;
        let (mut cx, _, _) = open_on(talk, |cx| {
            files_host(cx);
            files_begin_as(cx, png(480, 240));
        });
        cx.simulate_touch(touch);
        let given = conversations::frame::Given {
            full_width,
            fold,
            ..Default::default()
        };
        super::full_width::framed(&mut cx, &given);
        cx.simulate_media_state("chat-message-m4-block-1/film", at_a_second(0));
        for pane in [1100., 300.] {
            let row = laid(cx.node("chat-message-m4-row"), cx.styles(), pane);
            let line = row.place(line).expect("its line is drawn");
            let mut said = row.said().into_iter();
            let under = said.rfind(|said| said.says == "and landed");
            let under = under.expect("what follows is drawn");
            let apart = under.drawn.top - line.bottom;
            parted.push(((touch, full_width, fold), pane, apart));
        }
    }
    let far = |(_, _, apart): &&(_, _, f32)| !(0. ..16.).contains(apart);
    let far: Vec<_> = parted.iter().filter(far).collect();
    assert!(far.is_empty(), "{far:?} of {parted:?}");
}

#[test]
fn a_picture_too_narrow_for_a_hand_to_go_along_has_no_line_in_its_message() {
    let (mut cx, _, _) = opened_carrying(vec![tape()]);
    cx.simulate_media_state(format!("{CARD}/film"), at_a_second(0));
    assert!(cx.find(&format!("{CARD}/play/line")).is_none());
}

#[test]
fn a_picture_held_in_its_message_stands_opened_whole_and_goes_on_there() {
    let (mut cx, _, _) = opened_carrying(vec![tape()]);
    let (film, large) = (format!("{CARD}/film"), "gallery/picture/0");
    let held = view::MediaState {
        playback: view::Playback::Idle,
        ..at_a_second(3)
    };
    cx.simulate_media_state(film.clone(), held.clone());
    cx.simulate_click(CARD);
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (0., 50.), (600., 400.));
    cx.run_until_parked();
    assert_eq!(asked_of(&cx, large), (None, vec![]), "opening asks nothing");
    cx.simulate_media_state(large, held);
    assert_eq!(asked_of(&cx, large), (None, vec![]));
    cx.simulate_click("Play");
    assert_eq!(asked_of(&cx, large), (None, vec![wire::PlayCommand::GoOn]));
    cx.simulate_click("gallery/close");
    cx.run_until_parked();
    assert_eq!(asked_of(&cx, &film), (None, vec![]), "nor does closing");
}

#[test]
fn a_video_that_told_its_length_stands_at_its_end_and_goes_on_from_where_it_is_taken() {
    use crate::attach::Place::Card;
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    cx.simulate_click(&format!("{CARD}/play"));
    cx.run_until_parked();
    let (video, line) = (format!("{CARD}/video"), format!("{CARD}/watched/line"));
    assert!(cx.find(&line).is_none());
    cx.simulate_media_state(video.clone(), at_a_second(0));
    let over = view::MediaState {
        status: view::MediaStatus::Gone,
        ..at_a_second(8)
    };
    cx.simulate_media_state(video.clone(), over);
    assert_eq!(watched(&view), Some((CLIP.into(), Card, true)));
    cx.simulate_focus(&line);
    cx.simulate_key_down(&line, "left");
    let back = wire::PlayCommand::GoTo { at_ms: 7_600 };
    assert_eq!(asked_of(&cx, &video), (Some(false), vec![back]));
    let over = view::MediaState {
        status: view::MediaStatus::Gone,
        length_ms: 0,
        ..at_a_second(8)
    };
    cx.simulate_media_state(video, over);
    assert_eq!(watched(&view), None, "an app that tells no length ends it");
}

fn notes() -> conversations::message::Attachment {
    conversations::message::Attachment {
        path: "/chat/general/m4/notes.pdf".into(),
        name: "notes.pdf".into(),
        content_type: "application/pdf".into(),
        ..tape()
    }
}

#[test]
fn a_files_name_opens_it_beside_the_room_and_download_answers_on_its_own_button() {
    use view::methods::{FileSave, LinkPlace};
    let (mut cx, view, _) = opened_carrying(vec![notes()]);
    cx.simulate_click(&format!("{CARD}/named"));
    cx.run_until_parked();
    let chain = view.read(|chat| chat.session.chain_id.clone());
    let link = crate::links::file_link(&chain, &notes()).expect("a link");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [link]);

    let save = format!("{CARD}/save");
    let named = cx.interactivity(&save).aria.label.as_deref();
    assert_eq!(named, Some("Download notes.pdf"));
    cx.host().handle::<FileSave>(|_| Ok(false));
    cx.simulate_click(&save);
    cx.run_until_parked();
    assert_eq!(cx.answers(), [], "the person put the save dialog away");
    cx.host().handle::<FileSave>(|_| Ok(true));
    cx.simulate_click(&save);
    cx.run_until_parked();
    assert_eq!(cx.answers(), [(1, "Downloaded notes.pdf")]);
}

#[test]
fn a_download_is_seen_to_go_until_the_host_answers_and_is_asked_for_once() {
    use view::methods::FileSave;
    let (mut cx, view, _) = opened_carrying(vec![notes()]);
    let save = format!("{CARD}/save");
    let goes = |cx: &TestAppContext, id: &str| cx.interactivity(id).aria.busy;
    for answer in [Ok(true), Ok(false), Err(Error::new("host_fault", "full"))] {
        cx.host().never::<FileSave>();
        assert!(!goes(&cx, &save), "{answer:?}");
        cx.simulate_click(&save);
        cx.run_until_parked();
        assert!(goes(&cx, &save), "{answer:?}");
        let asked = cx.host().requests::<FileSave>().len();
        cx.update(&view, |chat, _, cx| {
            chat.save_file(&notes(), save.clone(), cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<FileSave>().len(), asked, "{answer:?}");
        cx.host().handle::<FileSave>(move |_| answer.clone());
        cx.host().answer_held::<FileSave>();
        cx.run_until_parked();
        assert!(!goes(&cx, &save), "over, however it ended");
    }
    assert_eq!(cx.answers(), [(1, "Downloaded notes.pdf")]);
}

#[test]
fn an_open_pictures_download_is_seen_to_go_on_a_desktop_and_on_a_phone() {
    use view::methods::FileSave;
    let (mut cx, view, _) = opened_with_a_picture();
    for phone in [false, true] {
        if phone {
            on_a_phone(&mut cx);
        }
        cx.update(&view, |chat, _, cx| {
            chat.open_gallery("post".into(), two_pictures(), 0, None, cx);
        });
        cx.run_until_parked();
        cx.host().never::<FileSave>();
        cx.simulate_click("gallery/save");
        cx.run_until_parked();
        assert!(cx.interactivity("gallery/save").aria.busy, "{phone}");
        cx.host().handle::<FileSave>(|_| Ok(true));
        cx.host().answer_held::<FileSave>();
        cx.run_until_parked();
        assert!(!cx.interactivity("gallery/save").aria.busy, "{phone}");
        assert_eq!(cx.answers().len(), 1, "{phone}: {:?}", cx.answers());
    }
}

#[test]
fn a_file_that_could_not_be_read_is_asked_for_again_with_a_press() {
    let talk = Talk::new();
    let mut held = rows();
    held.push(MsgRow {
        blocks: vec![conversations::Block::Attachment(notes())],
        ..row(4, 8, "")
    });
    *talk.rows.borrow_mut() = held;
    let (mut cx, _, _) = open_on(talk, |cx| {
        files_host(cx);
        cx.host()
            .refuse::<Ask<files_trait::Asked>>("unavailable", "the node is catching up");
    });
    assert!(cx.has_text(&words::FILE_FAILED), "{:?}", cx.texts());
    assert!(cx.find(&format!("{CARD}/save")).is_none());
    files_host(&mut cx);
    cx.simulate_click(&format!("{CARD}/again"));
    cx.run_until_parked();
    assert!(!cx.has_text(&words::FILE_FAILED), "{:?}", cx.texts());
    assert!(cx.find(&format!("{CARD}/save")).is_some());
}

pub(super) fn on_a_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
}

fn two_pictures() -> Vec<conversations::message::Attachment> {
    let mut second = tape();
    second.name = "other.png".into();
    vec![tape(), second]
}

#[test]
fn a_phone_shows_a_picture_whole_on_the_colours_of_that_picture() {
    use view::methods::FilePreview;
    use view::wire::FullBleed;
    let (mut cx, view, _) = opened_carrying(two_pictures());
    on_a_phone(&mut cx);
    cx.simulate_click("chat-message-m4-gallery/0");
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (0., 100.), (390., 400.));
    cx.run_until_parked();
    assert!(cx.host().requests::<FilePreview>().is_empty());
    let halves = ShrinkPicture {
        blobs: vec![CHUNK],
        columns: 1,
        rows: 2,
    };
    assert_eq!(cx.host().requests::<FileShrink>(), vec![halves; 2]);
    assert!(cx.has_text("1 of 2"));
    let bled = cx.interactivity("gallery").full_bleed;
    assert_eq!(bled, Some(FullBleed { dark: true }));
    let covers = |cx: &TestAppContext, at: usize| {
        let ground = cx.style(&format!("gallery/ground/{at}"));
        assert!(ground.background.is_some());
        ground.opacity
    };
    assert_eq!([covers(&cx, 0), covers(&cx, 1)], [Some(1.), Some(0.)]);
    let goes = |cx: &TestAppContext, at: usize| {
        let motion = cx.interactivity("gallery/image").motion.as_ref();
        let motion = motion.expect("the picture in front goes by a name");
        let moves = motion.moves.as_ref().expect("it goes from where it was");
        let name = moves.name.as_deref().unwrap_or_default();
        assert!(name.ends_with(&format!("/{at}")), "{name}");
        assert!(!moves.slides, "it stays under the finger");
    };
    goes(&cx, 0);
    cx.update(&view, |chat, _, cx| {
        let next = gallery_view::Step::Next;
        chat.picture_action(gallery_view::Action::Select(next), cx);
    });
    cx.run_until_parked();
    assert!(cx.has_text("2 of 2"));
    assert_eq!([covers(&cx, 0), covers(&cx, 1)], [Some(1.), Some(1.)]);
    goes(&cx, 1);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("gallery").is_none());
}

#[test]
fn a_picture_whose_colours_the_host_cannot_read_stands_on_the_plain_dark_ground() {
    let (mut cx, _view, _) = opened_carrying(vec![tape()]);
    cx.host()
        .refuse::<FileShrink>("malformed_request", "no picture");
    cx.simulate_click("chat-message-m4-block-0");
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (500., 50.), (64., 64.));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<FileShrink>().len(), 1);
    assert!(cx.find("gallery/ground/0").is_some());
}

#[test]
fn a_phone_that_reads_no_colours_hands_its_pictures_to_the_device_viewer() {
    use view::methods::{FilePreview, HostMethods, Hosted, Method};
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (mut cx, view, _) = open_on(talk, |cx| {
        files_host(cx);
        cx.host().handle::<HostMethods>(|()| {
            Ok(Hosted {
                level: 95,
                kinds: view::methods::ALL
                    .iter()
                    .copied()
                    .filter(|kind| *kind != FileShrink::KIND)
                    .map(str::to_owned)
                    .collect(),
            })
        });
    });
    cx.host().never::<FilePreview>();
    on_a_phone(&mut cx);
    cx.update(&view, |chat, _, cx| {
        chat.see(("post".into(), None), two_pictures(), 1, None, true, cx)
    });
    cx.run_until_parked();
    let sent = cx.host().requests::<FilePreview>();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].selected, 1);
    assert!(cx.find("gallery").is_none());
}

fn unsupported() -> view::MediaState {
    view::MediaState {
        status: view::MediaStatus::Unsupported,
        ..Default::default()
    }
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn copies(node: &wire::Node, name: &str) -> usize {
    let here = usize::from(node.key() == Some(name));
    here + node
        .children()
        .iter()
        .map(|child| copies(child, name))
        .sum::<usize>()
}

#[test]
fn a_phone_plays_in_place_and_takes_the_same_film_to_the_gallery_and_back() {
    use crate::attach::Place::{Card, Gallery};
    use view::methods::FilePreview;
    let tile = "chat-message-m4-gallery/1";
    for (files, origin, tapped) in [
        (vec![clip()], CARD, "chat-message-m4-block-0/screen"),
        (vec![clip(), clip()], tile, tile),
    ] {
        let (mut cx, view, _) = opened_carrying(files);
        go(&mut cx, &view, &Address::of(::chat::room("general")));
        on_a_phone(&mut cx);
        cx.host().never::<FilePreview>();
        let piece = format!("{origin}/video");
        let full = format!("{origin}/full");
        assert!(cx.interactivity(tapped).consumes_click);
        press(&mut cx, tapped);
        assert!(cx.host().requests::<FilePreview>().is_empty());
        assert!(cx.find("gallery").is_none());
        assert_eq!(watched(&view), Some((CLIP.into(), Card, false)));
        assert_eq!(asked_of(&cx, &piece), (Some(false), vec![]));
        if origin == tile {
            let wide = cx.style(tile).size.width;
            assert_eq!(view::testing::drawn_px(wide), Some(320.));
            let moved = super::picture_line::lines_moved(&cx);
            assert!(
                moved
                    .iter()
                    .any(|(id, x)| id == "chat-message-m4-gallery" && *x > 0.)
            );
            let other = "chat-message-m4-gallery/0";
            cx.simulate_focus(tile);
            for (from, key, to) in [(tile, "left", other), (other, "right", tile)] {
                cx.simulate_key_down(from, key);
                cx.run_until_parked();
                assert_eq!(cx.focused().and_then(wire::Node::key), Some(to));
            }
            cx.simulate_media_state("chat-message-m4-gallery/0/poster", unsupported());
            assert!(cx.find("chat-message-m4-gallery/0/video").is_none());
        }
        cx.simulate_media_state(piece.clone(), at_a_second(3));
        assert!(cx.find(&format!("{origin}/watched/line")).is_some());
        assert!(cx.interactivity(&full).consumes_click);
        press(&mut cx, &full);
        assert_eq!(copies(cx.root(), &piece), 1, "on the first draw too");
        cx.simulate_bounds("gallery/room", (0., 50.), (390., 400.));
        cx.run_until_parked();
        assert_eq!(copies(cx.root(), &piece), 1);
        assert!(cx.find("chat-gallery/video").is_none());
        assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
        assert_eq!(asked_of(&cx, &piece), (Some(false), vec![]));
        assert!(cx.has_text("0:03") && cx.has_text("0:08"));
        cx.simulate_media_state(piece.clone(), at_a_second(4));
        assert!(cx.has_text("0:04"));
        press(&mut cx, "chat-gallery/play/hold");
        cx.simulate_back();
        cx.run_until_parked();
        assert!(cx.find("gallery").is_none());
        assert_eq!(watched(&view), Some((CLIP.into(), Card, true)));
        assert_eq!(asked_of(&cx, &piece), (Some(true), vec![]));
        press(&mut cx, tapped);
        press(&mut cx, &full);
        assert!(cx.has_text("0:04"));
        press(&mut cx, "gallery/close");
        assert_eq!(asked_of(&cx, &piece), (Some(false), vec![]));
        assert_eq!(watched(&view), Some((CLIP.into(), Card, false)));
        assert!(cx.host().requests::<FilePreview>().is_empty());
    }
}

#[test]
fn returning_to_a_room_does_not_play_its_film_again() {
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    let room = Address::of(::chat::room("general"));
    go(&mut cx, &view, &room);
    on_a_phone(&mut cx);
    press(&mut cx, &format!("{CARD}/screen"));
    let piece = format!("{CARD}/video");
    assert_eq!(asked_of(&cx, &piece).0, Some(false));
    go(&mut cx, &view, &elsewhere());
    assert_eq!(watched(&view), None);
    go(&mut cx, &view, &room);
    assert!(cx.find(&piece).is_none());
    assert!(cx.find(&format!("{CARD}/poster")).is_some());
}

#[test]
fn hiding_replies_ends_only_the_film_playing_in_those_replies() {
    use conversations::Block::Attachment;
    let talk = carrying(vec![clip()]);
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        blocks: vec![Attachment(tape()), Attachment(clip())],
        ..row(5, 8, "")
    });
    let (mut cx, view) = super::threads::a_whole_page_with(talk, files_host);
    super::below::framed(&mut cx, true);
    let replies = "chat-message-m2-replies";
    press(&mut cx, &format!("{CARD}/screen"));
    press(&mut cx, replies);
    press(&mut cx, replies);
    assert_eq!(asked_of(&cx, &format!("{CARD}/video")).0, Some(false));
    press(&mut cx, replies);
    press(&mut cx, "chat-message-m5-gallery/1");
    let piece = "chat-message-m5-gallery-in-thread/1/video";
    assert_eq!(asked_of(&cx, piece).0, Some(false));
    press(&mut cx, replies);
    assert_eq!(watched(&view), None);
    press(&mut cx, replies);
    assert!(cx.find(piece).is_none());
    assert!(cx.find("chat-message-m5-gallery/1/poster").is_some());
}

#[test]
fn leaving_a_thread_shown_on_its_own_ends_its_film_even_in_the_same_room() {
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = vec![conversations::Block::Attachment(clip())];
    let (mut cx, view, _) = super::back::thread_frame(talk, files_host);
    on_a_phone(&mut cx);
    let id = "chat-message-m1-block-0-in-thread";
    press(&mut cx, &format!("{id}/screen"));
    assert_eq!(asked_of(&cx, &format!("{id}/video")).0, Some(false));
    let here = Address::of(a_page());
    go(&mut cx, &view, &here);
    assert_eq!(watched(&view), None);
    let thread = crate::place::in_thread(&here.place_key(), Some(1));
    let route = conversations::link::path(&thread, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    assert!(cx.find(&format!("{id}/video")).is_none());
    assert!(cx.find(&format!("{id}/poster")).is_some());
}

#[test]
fn a_video_pressed_in_a_thread_seeks_in_its_tile_and_stops_when_the_gallery_steps_away() {
    use conversations::Block::Attachment;
    let talk = Talk::new();
    talk.rows.borrow_mut()[0].blocks = vec![Attachment(tape()), Attachment(clip())];
    let (mut cx, view, _) = super::back::thread_frame(talk, files_host);
    on_a_phone(&mut cx);
    let id = "chat-message-m1-gallery/1";
    let piece = "chat-message-m1-gallery-in-thread/1/video";
    let line = &format!("{id}/watched/line");
    press(&mut cx, id);
    assert_eq!(asked_of(&cx, piece), (Some(false), vec![]));
    cx.simulate_media_state(piece, at_a_second(1));
    cx.simulate_bounds(&format!("{id}/watched/room"), (20., 300.), (320., 44.));
    let down = view::MouseDownEvent {
        button: view::MouseButton::Left,
        position: view::Point {
            x: view::px(180.),
            y: view::px(310.),
        },
        click_count: 1,
        ..Default::default()
    };
    cx.simulate_mouse_down(line, down);
    cx.simulate_drag(line, 80., 0.);
    let seek = wire::PlayCommand::GoTo { at_ms: 6_000 };
    assert_eq!(asked_of(&cx, piece), (Some(true), vec![seek]));
    cx.simulate_release(line);
    assert_eq!(asked_of(&cx, piece).0, Some(false));
    press(&mut cx, &format!("{id}/full"));
    assert!(cx.has_text("0:06"));
    cx.simulate_focus("gallery");
    cx.simulate_key_down("gallery", "left");
    cx.run_until_parked();
    assert_eq!(watched(&view), None);
    assert!(cx.find(piece).is_none());
}

#[test]
fn a_wide_touch_window_draws_the_film_to_its_edges_and_offers_download_when_held() {
    use view::methods::FileSave;
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    let task = Address::of_root_key("ducktape-industries/task task 37").expect("a task");
    go(&mut cx, &view, &task);
    on_a_phone(&mut cx);
    let piece = format!("{CARD}/video");
    press(&mut cx, &format!("{CARD}/screen"));
    cx.simulate_media_state(piece.clone(), at_a_second(2));
    press(&mut cx, &format!("{CARD}/full"));
    cx.simulate_resize(844., 390.);
    cx.run_until_parked();
    assert_eq!(
        cx.interactivity("gallery").full_bleed,
        Some(wire::FullBleed { dark: true })
    );
    assert!(cx.find("gallery/close").is_none());
    assert!(cx.find("chat-gallery/play/line").is_none());
    press(&mut cx, "chat-gallery/screen");
    assert_eq!(asked_of(&cx, &piece), (Some(true), vec![]));
    assert!(cx.find("chat-gallery/play/line").is_some());
    cx.host().handle::<FileSave>(|_| Ok(true));
    press(&mut cx, "gallery/save");
    assert_eq!(cx.host().requests::<FileSave>().len(), 1);
    press(&mut cx, "gallery/close");
    assert_eq!(asked_of(&cx, &piece), (Some(true), vec![]));
}

#[test]
fn one_tap_opens_a_film_the_player_cannot_start_without_a_refusal_in_between() {
    use view::methods::FilePreview;
    let tile = "chat-message-m4-gallery/1";
    let failed = view::MediaState {
        status: view::MediaStatus::Failed,
        detail: "The player cannot open this file".into(),
        ..Default::default()
    };
    for (files, origin, target, refusal) in [
        (vec![clip()], CARD, format!("{CARD}/screen"), failed.clone()),
        (vec![clip()], CARD, format!("{CARD}/play"), unsupported()),
        (vec![tape(), clip(), clip()], tile, tile.to_owned(), failed),
    ] {
        let (mut cx, view, _) = opened_carrying(files);
        on_a_phone(&mut cx);
        cx.host().never::<FilePreview>();
        press(&mut cx, &target);
        let piece = format!("{origin}/video");
        cx.simulate_media_state(
            piece.clone(),
            view::MediaState {
                length_ms: 8_000,
                ..Default::default()
            },
        );
        assert!(cx.host().requests::<FilePreview>().is_empty());
        cx.simulate_media_state(piece, refusal);
        cx.run_until_parked();
        assert_eq!(watched(&view), None);
        assert!(!cx.has_text("The player cannot open this file"));
        assert!(!cx.has_text(&words::VIDEO_UNSUPPORTED));
        assert!(view.read(|chat| chat.files().unplayed.is_none()));
        assert!(cx.find(&format!("{origin}/opening")).is_some());
        let sent = cx.host().requests::<FilePreview>();
        assert_eq!(sent.len(), 1);
        let selected = usize::from(origin == tile);
        assert_eq!(sent[0].files.len(), selected + 1);
        assert_eq!(sent[0].selected as usize, selected);
        assert_eq!(sent[0].files[selected].name, "clip.mp4");
        assert_eq!(sent[0].files[selected].blobs, vec![CHUNK]);
        if origin == tile {
            assert_eq!(sent[0].files[0].name, "tape.png");
        }
    }
}

#[test]
fn when_the_viewer_needs_a_fresh_press_it_says_so_and_play_goes_straight_to_it() {
    use view::methods::{FilePreview, refusal::NEEDS_GESTURE};
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    on_a_phone(&mut cx);
    cx.host()
        .refuse::<FilePreview>(NEEDS_GESTURE, "needs a press");
    press(&mut cx, &format!("{CARD}/screen"));
    cx.simulate_media_state(format!("{CARD}/video"), unsupported());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<FilePreview>().len(), 1);
    assert!(cx.find(&format!("{CARD}/opening")).is_none());
    assert!(cx.has_text(&words::OPEN_TO_TRY_AGAIN));
    cx.host().never::<FilePreview>();
    press(&mut cx, &format!("{CARD}/play"));
    assert_eq!(watched(&view), None);
    assert_eq!(cx.host().requests::<FilePreview>().len(), 2);
}

#[test]
fn a_video_cannot_spend_a_later_press_or_open_on_a_denial_or_a_computer() {
    use view::methods::FilePreview;
    for case in ["computer", "denied", "paused", "enlarged", "elsewhere"] {
        let (mut cx, _view, _) = opened_carrying(vec![clip()]);
        if case != "computer" {
            on_a_phone(&mut cx);
        }
        cx.host().never::<FilePreview>();
        press(&mut cx, &format!("{CARD}/play"));
        let mut refusal = unsupported();
        match case {
            "denied" => refusal.status = view::MediaStatus::Denied,
            "paused" => press(&mut cx, &format!("{CARD}/screen")),
            "enlarged" => {
                press(&mut cx, &format!("{CARD}/full"));
                press(&mut cx, "gallery/close");
            }
            "elsewhere" => cx.simulate_mouse_down("chat-root", view::MouseDownEvent::default()),
            _ => {}
        }
        cx.simulate_media_state(format!("{CARD}/video"), refusal);
        cx.run_until_parked();
        assert!(cx.host().requests::<FilePreview>().is_empty(), "{case}");
    }
}

#[test]
fn a_phone_explains_a_refusal_during_play_and_the_next_tap_tries_the_device_viewer() {
    use view::methods::FilePreview;
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    on_a_phone(&mut cx);
    cx.host().never::<FilePreview>();
    press(&mut cx, &format!("{CARD}/screen"));
    cx.simulate_media_state(format!("{CARD}/video"), at_a_second(0));
    assert_eq!(copies(cx.node(&format!("{CARD}/status")), "spinner"), 0);
    let failed = view::MediaState {
        status: view::MediaStatus::Failed,
        detail: "This file is incomplete".into(),
        ..Default::default()
    };
    cx.simulate_media_state(format!("{CARD}/video"), failed);
    cx.run_until_parked();
    assert_eq!(watched(&view), None);
    assert!(cx.has_text("This file is incomplete"));
    assert!(cx.host().requests::<FilePreview>().is_empty());
    press(&mut cx, &format!("{CARD}/play"));
    assert_eq!(cx.host().requests::<FilePreview>().len(), 1);
}

#[test]
fn a_phone_hands_a_refused_video_to_the_device_viewer_with_the_pictures_beside_it() {
    use view::methods::FilePreview;
    for (files, tapped, selected) in [
        (vec![tape(), clip()], "chat-message-m4-gallery/1", 1),
        (vec![clip()], "chat-message-m4-block-0/play", 0),
    ] {
        let named: Vec<String> = files.iter().map(|file| file.name.clone()).collect();
        let (mut cx, view, _) = opened_carrying(files);
        cx.host().never::<FilePreview>();
        on_a_phone(&mut cx);
        let origin = tapped.strip_suffix("/play").unwrap_or(tapped);
        cx.simulate_media_state(format!("{origin}/poster"), unsupported());
        let keeps = cx.interactivity(tapped).consumes_click;
        assert!(keeps, "{tapped}: its message hears no press");
        cx.simulate_click(tapped);
        cx.run_until_parked();
        let sent = cx.host().requests::<FilePreview>();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].selected, selected);
        let sent: Vec<String> = sent[0].files.iter().map(|file| file.name.clone()).collect();
        assert_eq!(sent, named);
        assert!(cx.find("gallery").is_none());
        assert_eq!(watched(&view), None);
    }
}

#[test]
fn a_phone_opens_a_refused_video_without_waiting_for_another_beside_it_and_says_so() {
    use view::methods::FilePreview;
    let another = conversations::message::Attachment {
        path: "/chat/general/m4/another.mp4".into(),
        name: "another.mp4".into(),
        ..clip()
    };
    let line = vec![another, tape(), clip()];
    for (files, tapped, over, handed) in [
        (
            line,
            "chat-message-m4-gallery/2",
            "chat-message-m4-gallery/2/opening",
            vec!["tape.png", "clip.mp4"],
        ),
        (
            vec![clip()],
            "chat-message-m4-block-0/play",
            "chat-message-m4-block-0/opening",
            vec!["clip.mp4"],
        ),
    ] {
        let (mut cx, _view, _) = opened_carrying(files);
        on_a_phone(&mut cx);
        let origin = tapped.strip_suffix("/play").unwrap_or(tapped);
        cx.simulate_media_state(format!("{origin}/poster"), unsupported());
        cx.host().handle::<FilePreview>(|_| Ok(true));
        cx.simulate_click(tapped);
        cx.run_until_parked();
        assert!(cx.find(over).is_none(), "the viewer was closed");
        cx.host().never::<FilePreview>();
        for _ in 0..2 {
            cx.simulate_click(tapped);
            cx.run_until_parked();
            assert!(cx.find(over).is_some(), "{tapped} says that it opens");
        }
        let sent = cx.host().requests::<FilePreview>();
        assert_eq!(sent.len(), 2, "one that opens is not asked for again");
        let names: Vec<&str> = (sent[1].files.iter())
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, handed);
        assert_eq!(sent[1].selected as usize, handed.len() - 1);
    }
}

#[test]
fn what_plays_in_a_frame_stops_once_the_frame_is_out_of_sight() {
    let (mut cx, view, _) = opened_carrying(vec![clip()]);
    cx.simulate_click("chat-message-m4-block-0/play");
    cx.run_until_parked();
    assert!(watched(&view).is_some());
    super::back::hidden(&mut cx, true);
    assert_eq!(watched(&view), None);
}

#[test]
fn a_picked_picture_shows_itself_while_it_goes_up_and_its_cover_leaves_once_it_is_kept() {
    use crate::composer::attachments::Upload;
    use view::methods::{FileRead, OpPut, Picked, Putting};
    let (mut cx, view, _talk) = open_on(Talk::new(), |_| {});
    cx.host().handle::<FileRead>(|_| Ok(png(4, 4)));
    let put = cx.host().stream::<OpPut>();
    let target = crate::composer::Target::Post {
        channel: place(),
        thread: None,
    };
    let picked = Picked {
        file: 3,
        name: "shot.png".into(),
        size: 40,
    };
    cx.update(&view, |chat, _, cx| chat.attach(&target, vec![picked], cx));
    cx.run_until_parked();
    let id = view.read(|chat| chat.drafts.get(&target.key()).unwrap().attachments[0].id);
    let part = |name: &str| format!("draft-{}/file/{id}/{name}", place());
    let shows_itself = |cx: &TestAppContext| {
        let parts = cx.node(&part("photo")).children().iter();
        parts
            .filter(|part| matches!(part, view::wire::Node::Image { .. }))
            .count()
    };
    assert_eq!(
        shows_itself(&cx),
        1,
        "read from the device, not the network"
    );
    assert!(!cx.has_text("shot.png"), "the picture says which one it is");
    put.send(Putting::Sent(20));
    cx.run_until_parked();
    assert!(cx.find("cover").is_some());

    let mut turns = |upload: Upload| {
        cx.update(&view, |chat, _, cx| {
            let mut draft = chat.drafts.get_mut(&target.key());
            let file = draft.as_mut().and_then(|draft| draft.file_mut(id));
            file.expect("the picture staged").upload = upload;
            cx.notify();
        });
        cx.run_until_parked();
        ["cover", "goes-up", "popped"].map(|part| cx.find(part).is_some())
    };
    assert_eq!(turns(Upload::Committing), [true, true, false]);
    assert_eq!(turns(Upload::Landed(tape())), [false, false, true]);
    assert_eq!(turns(Upload::Failed("too large".into())), [false; 3]);
    assert!(cx.has_text("too large"), "{:?}", cx.texts());
    assert_eq!(shows_itself(&cx), 1);
}

#[test]
fn a_gallery_says_which_file_it_shows_how_large_it_is_and_what_was_downloaded() {
    use super::heard::told;
    use view::methods::FileSave;
    let (mut cx, view, _) = opened_with_a_picture();
    cx.update(&view, |chat, _, cx| {
        chat.open_gallery("post".into(), two_pictures(), 0, None, cx);
    });
    cx.run_until_parked();
    cx.simulate_bounds("gallery/room", (500., 50.), (64., 64.));
    cx.run_until_parked();
    let says = |cx: &TestAppContext, words: &str| {
        let told = told(cx);
        assert!(told.iter().any(|said| said == words), "{words}: {told:?}");
    };
    cx.simulate_focus("gallery");
    cx.simulate_key_down("gallery", "right");
    cx.run_until_parked();
    says(&cx, "other.png, 2 of 2");
    cx.simulate_click("gallery/grow");
    cx.run_until_parked();
    says(&cx, "Zoom 200%");
    cx.host().handle::<FileSave>(|_| Ok(true));
    let named = cx.interactivity("gallery/save").aria.label.as_deref();
    assert_eq!(named, Some("Download"));
    cx.simulate_click("gallery/save");
    cx.run_until_parked();
    says(&cx, "Downloaded");
    assert_eq!(cx.answers(), [(1, "Downloaded")]);
    let refusal = Error::new("host_fault", "the disk is full");
    let why = view::design::sentence(&refusal);
    cx.host().handle::<FileSave>(move |_| Err(refusal.clone()));
    cx.simulate_click("gallery/save");
    cx.run_until_parked();
    says(&cx, &why);
    assert!(
        cx.find("gallery/unsaved").is_some(),
        "over the picture, not behind it"
    );
}

#[test]
fn a_phones_screen_reader_turns_a_gallery_a_file_at_a_time() {
    use view::wire::Action;
    let (mut cx, view, _) = opened_with_a_picture();
    on_a_phone(&mut cx);
    cx.update(&view, |chat, _, cx| {
        chat.open_gallery("post".into(), two_pictures(), 0, None, cx);
    });
    cx.run_until_parked();
    let place = |cx: &TestAppContext| {
        let value = cx.interactivity("gallery/place").aria.value.clone();
        value.expect("where it stands").to_string()
    };
    assert_eq!(place(&cx), "1 of 2");
    cx.simulate_a11y_action("gallery/place", Action::Increment, None);
    cx.run_until_parked();
    assert_eq!(place(&cx), "2 of 2");
    cx.simulate_a11y_action("gallery/place", Action::Decrement, None);
    cx.run_until_parked();
    assert_eq!(place(&cx), "1 of 2");
}
