//! A file a message carries: read once, and kept when its conversation closes, since its path
//! and snapshot name bytes that never change.
use super::*;
use files::BlobId;
use view::methods::BlobGet;

const SNAPSHOT: [u8; 32] = [5; 32];
const OBJECT: [u8; 32] = [6; 32];
const CHUNK: [u8; 32] = [9; 32];
const TAPE: &str = "/chat/general/m4/tape.png";

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(13u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

fn stored(id: &str) -> Option<Vec<u8>> {
    let object = files::FileObj {
        size: 3,
        chunks: vec![BlobId::Sha256(CHUNK)],
        meta: Default::default(),
    };
    let named = format!("sha256:{}", abi::hex(&OBJECT[..]));
    Some(match id == named {
        true => abi::encode(&object),
        false => png(96, 96),
    })
}

fn files_reply(query: files::Query) -> files::Reply {
    match query {
        files::Query::Stat { path, .. } => stat(path, OBJECT),
        query => panic!("unexpected files query: {query:?}"),
    }
}

fn stat(path: String, object: [u8; 32]) -> files::Reply {
    let node = files::Node::File {
        file: BlobId::Sha256(object),
        size: 3,
        exec: false,
    };
    files::Reply::Stat {
        snapshot: Some(BlobId::Sha256(SNAPSHOT)),
        entry: Some(files::EntryInfo {
            path,
            node,
            meta: Default::default(),
        }),
    }
}

fn files_host(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Ask<files::Files>>(|query| Ok(files_reply(query)));
    cx.host().handle::<BlobGet>(|id| Ok(stored(&id)));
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

fn holding_text(id: &str) -> Option<Vec<u8>> {
    let named = format!("sha256:{}", abi::hex(&OBJECT[..]));
    match id == named {
        true => stored(id),
        false => Some(b"a tape's notes, no picture".to_vec()),
    }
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

fn elsewhere() -> Address {
    Address::of_root_key("ducktape-industries/pages page 7\0block:6").expect("a block's address")
}

fn go(cx: &mut TestAppContext, view: &Entity<Conversation>, to: &Address) {
    let route = conversations::link::path(to, None).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
    let open = view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()));
    assert_eq!(open, Some(to.place_key()));
}

fn drawn(view: &Entity<Conversation>) -> bool {
    view.read(|chat| {
        let key = (TAPE.to_owned(), SNAPSHOT);
        chat.shown_files
            .get(&key)
            .is_some_and(|shown| shown.picture.is_some())
    })
}

fn stats(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<files::Files>>();
    asked
        .iter()
        .filter(|query| matches!(query, files::Query::Stat { .. }))
        .count()
}

fn opened_with_a_picture() -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    open_on(talk, files_host)
}

#[test]
fn a_file_said_to_be_a_picture_that_holds_none_ends_its_read_as_no_picture() {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = with_a_picture();
    let (_cx, view, _talk) = open_on(talk, |cx| {
        cx.host()
            .handle::<Ask<files::Files>>(|query| Ok(files_reply(query)));
        cx.host().handle::<BlobGet>(|id| Ok(holding_text(&id)));
    });
    view.read(|chat| assert_eq!(chat.tile(&tape()), crate::attach::Tile::NoPicture));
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
        cx.has_text(crate::words::PROPOSAL_NOT_TEXT),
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
        cx.host().never::<BlobGet>();
    });
    cx.host().handle::<BlobGet>(|id| Ok(stored(&id)));
    cx.host().answer_held::<BlobGet>();
    cx.host().never::<BlobGet>();
    cx.run_until_parked();
    let key = (TAPE.to_owned(), SNAPSHOT);
    let chunks_known = view.read(|chat| {
        chat.shown_files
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
    cx.host().handle::<BlobGet>(|id| Ok(stored(&id)));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    *talk.rows.borrow_mut() = with_a_picture();
    go(&mut cx, &view, &at());
    assert!(drawn(&view), "read again and drawn");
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
    let named = |id: [u8; 32]| format!("sha256:{}", abi::hex(&id[..]));
    let file = files::FileObj {
        size: site.len() as u64,
        chunks: vec![BlobId::Sha256(chunk)],
        meta: Default::default(),
    };
    let held = [
        (named(object), abi::encode(&file)),
        (named(chunk), site.clone()),
    ];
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
            .handle::<Ask<files::Files>>(move |query| match query {
                files::Query::Stat { path, .. } => Ok(stat(path, object)),
                query => panic!("a zip is read by its chunks, not asked of files: {query:?}"),
            });
        cx.host().handle::<BlobGet>(move |id| {
            let found = held.iter().find(|(named, _)| *named == id);
            Ok(found.map(|(_, bytes)| bytes.clone()))
        });
    });
    let key = (SITE.to_owned(), SNAPSHOT);
    let drawn_as_a_site =
        view.read(|chat| chat.shown_files.get(&key).is_some_and(|shown| shown.site));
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
fn reopening_reads_the_held_object_without_waiting_for_other_paths_or_snapshots() {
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
    let (mut reopened, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        files_host(cx);
        cx.host().never::<Ask<files::Files>>();
    });
    assert!(drawn(&view));
    assert_eq!(stats(&reopened), 2);
    let asked = asked_for(&reopened);
    assert_eq!(asked.len(), 2);
    for file in [&elsewhere, &changed] {
        assert!(asked.contains(&(file.path.clone(), file.snapshot)));
        view.read(|chat| assert_eq!(chat.tile(file), crate::attach::Tile::Opening));
    }
    reopened.host().handle::<Ask<files::Files>>(|query| {
        let files::Query::Stat { at, .. } = query else {
            panic!("expected a stat");
        };
        Ok(files::Reply::Stat {
            snapshot: at,
            entry: None,
        })
    });
    reopened.host().answer_held::<Ask<files::Files>>();
    reopened.run_until_parked();
    for file in [&elsewhere, &changed] {
        view.read(|chat| assert_eq!(chat.tile(file), crate::attach::Tile::Missing));
    }
    assert!(drawn(&view));
}

#[test]
fn an_exact_stat_survives_restart_and_a_missing_blob_is_not_a_metadata_miss() {
    let (first, view, talk) = opened_with_a_picture();
    assert_eq!(stats(&first), 1);
    assert!(drawn(&view));
    let (next, view, talk) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        cx.host().handle::<BlobGet>(|_| Ok(None));
    });
    assert!(asked_for(&next).is_empty());
    assert_eq!(stats(&next), 0);
    assert_eq!(
        next.host().requests::<BlobGet>(),
        [format!("sha256:{}", abi::hex(&OBJECT))]
    );
    view.read(|chat| assert_eq!(chat.tile(&tape()), crate::attach::Tile::Failed));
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
        cx.host().handle::<Ask<files::Files>>(|query| match query {
            files::Query::Stat { at: Some(_), .. } => {
                Err(view::host::Error::new(program::code::NOT_FOUND, "pruned"))
            }
            files::Query::Stat { path, at: None } => {
                let mut reply = stat(path, OBJECT);
                if let files::Reply::Stat { snapshot, .. } = &mut reply {
                    *snapshot = Some(BlobId::Sha256([7; 32]));
                }
                Ok(reply)
            }
            _ => panic!("expected a stat"),
        });
    });
    assert!(drawn(&view));
    assert_eq!(stats(&first), 2);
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
        cx.host().handle::<BlobGet>(|id| {
            if id == format!("sha256:{}", abi::hex(&OBJECT)) {
                let file = files::FileObj {
                    size: 3,
                    chunks: vec![BlobId::Sha256(CHUNK)],
                    meta: [(files::sealed::WRAP.into(), "wrapped".into())].into(),
                };
                return Ok(Some(abi::encode(&file)));
            }
            Ok(None)
        });
    });
    let (next, view, _) = open_on(talk, |cx| {
        cx.host().share_store(&first.host());
        cx.host().never::<Ask<files::Files>>();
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
        cx.host().handle::<BlobGet>(|id| {
            if id == format!("sha256:{}", abi::hex(&[7; 32])) {
                let object = files::FileObj {
                    size: 3,
                    chunks: vec![BlobId::Sha256([10; 32])],
                    meta: Default::default(),
                };
                return Ok(Some(abi::encode(&object)));
            }
            Ok(stored(&id))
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
        let picture = view.read(|chat| chat.shown_picture(file)).unwrap();
        assert_eq!(picture.blobs, [format!("sha256:{}", abi::hex(&chunk))]);
    }
}

fn files_changed(cx: &mut TestAppContext, height: u64) {
    cx.host()
        .stream::<Changes<files::Files>>()
        .send(Some(view::methods::Change {
            height,
            keys: vec![files::tables::HEAD.key()],
        }));
    cx.run_until_parked();
}

fn missing(query: files::Query) -> files::Reply {
    match query {
        files::Query::Stat { .. } => files::Reply::Stat {
            snapshot: Some(BlobId::Sha256(SNAPSHOT)),
            entry: None,
        },
        files::Query::Head => files::Reply::Head(Some(head_at(SNAPSHOT))),
        files::Query::Diff { .. } => files::Reply::Diff(Vec::new()),
        other => panic!("unexpected files query: {other:?}"),
    }
}

fn head_at(snapshot: [u8; 32]) -> files::SnapshotRow {
    files::SnapshotRow {
        id: BlobId::Sha256(snapshot),
        seq: 2,
        parent: None,
        root: BlobId::Sha256([12; 32]),
        author: Principal::Account(7),
        height: 2,
        time: 1,
        message: String::new(),
    }
}

#[test]
fn a_pending_diff_cannot_consume_changes_for_files_outside_its_window() {
    const NEW: &str = "/shared/late/tape.png";
    for retain_old in [false, true] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = with_a_picture();
        let (mut cx, view, talk) = open_on(talk, |cx| {
            files_host(cx);
            cx.host().handle::<Ask<files::Files>>(|q| Ok(missing(q)));
        });
        view.read(|chat| assert_eq!(chat.tile(&tape()), crate::attach::Tile::Missing));
        cx.host().never::<Ask<files::Files>>();
        files_changed(&mut cx, 2);
        let queries = cx.host().requests::<Ask<files::Files>>();
        assert!(matches!(queries.last(), Some(files::Query::Head)));
        let mut late = tape();
        late.path = NEW.into();
        if !retain_old {
            *talk.rows.borrow_mut() = rows();
        }
        talk.rows.borrow_mut().push(MsgRow {
            blocks: vec![conversations::Block::Attachment(late.clone())],
            ..row(5, 8, "")
        });
        cx.host().handle::<Ask<files::Files>>(|q| Ok(missing(q)));
        if retain_old {
            cx.host()
                .stream::<Changes<conversations::Conversations>>()
                .send(None);
            cx.run_until_parked();
        } else {
            go(&mut cx, &view, &elsewhere());
        }
        view.read(|chat| assert_eq!(chat.tile(&late), crate::attach::Tile::Missing));
        cx.host().handle::<Ask<files::Files>>(|query| {
            let head = head_at([11; 32]);
            Ok(match query {
                files::Query::Head => files::Reply::Head(Some(head)),
                files::Query::Diff { from, to, prefix } => {
                    let changed = from != to && NEW.starts_with(&prefix);
                    let entry = files::DiffEntry {
                        path: NEW.into(),
                        kind: files::DiffKind::Added,
                    };
                    files::Reply::Diff(changed.then_some(entry).into_iter().collect())
                }
                files::Query::Stat { path, .. } if path == NEW => stat(path, OBJECT),
                other => missing(other),
            })
        });
        files_changed(&mut cx, 3);
        cx.host().answer_held::<Ask<files::Files>>();
        cx.run_until_parked();
        view.read(|chat| assert!(chat.shown_picture(&late).is_some()));
    }
}

#[test]
fn picture_keys_and_pinch_share_the_open_modal_and_never_step_while_zoomed() {
    use view::wire::gpui::{PinchEvent, TouchPhase, point, px};
    for count in [1, 2] {
        let (mut cx, view, _) = opened_with_a_picture();
        let reads = cx.host().requests::<BlobGet>().len();
        let open = |cx: &mut TestAppContext| {
            cx.update(&view, |chat, _, cx| {
                chat.open_gallery(vec![tape(); count], 0, cx);
            });
            cx.run_until_parked();
            cx.simulate_bounds("chat-gallery/room", (500., 50.), (64., 64.));
            cx.run_until_parked();
            assert!(cx.has_text("1×"));
        };
        open(&mut cx);
        assert_eq!(cx.find("chat-gallery/next").is_some(), count > 1);
        assert_eq!(cx.find("chat-picture/open").is_some(), count == 1);
        cx.simulate_pinch(
            "chat-gallery/stage",
            PinchEvent {
                position: point(px(532.), px(82.)),
                delta: 1.,
                modifiers: Default::default(),
                phase: TouchPhase::Started,
            },
        );
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_key_down("chat-gallery", "right");
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_key_down("chat-gallery", "0");
        cx.run_until_parked();
        assert!(cx.has_text("1×"));
        cx.simulate_key_down("chat-gallery", "right");
        cx.run_until_parked();
        assert_eq!(cx.has_text("2 / 2"), count > 1);
        cx.simulate_click("chat-gallery/grow");
        cx.run_until_parked();
        assert!(cx.has_text("2×"));
        cx.simulate_click("chat-gallery/close");
        cx.run_until_parked();
        assert!(cx.find("chat-gallery").is_none());
        open(&mut cx);
        assert_eq!(cx.host().requests::<BlobGet>().len(), reads);
    }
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
    assert!(cx.find("chat-gallery").is_none());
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

fn opened_carrying(
    files: Vec<conversations::message::Attachment>,
) -> (TestAppContext, Entity<Conversation>, Talk) {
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
    open_on(talk, files_host)
}

fn watched(view: &Entity<Conversation>) -> Option<(String, crate::attach::Place, bool)> {
    view.read(|chat| {
        (chat.watching.as_ref())
            .map(|watching| (watching.key.0.clone(), watching.at, watching.paused))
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
    assert!(cx.find("chat-gallery/grow").is_none());
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
    cx.simulate_click("chat-gallery/screen");
    cx.run_until_parked();
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, true)));
    cx.simulate_click("chat-gallery/previous");
    cx.run_until_parked();
    assert!(cx.has_text("1 / 2"));
    assert!(cx.find("chat-gallery/grow").is_some());
    assert_eq!(watched(&view), None);
    cx.simulate_key_down("chat-gallery", "right");
    cx.run_until_parked();
    assert!(cx.find("chat-gallery/poster").is_some());
    assert_eq!(watched(&view), None);
    cx.simulate_click("chat-gallery/screen");
    cx.run_until_parked();
    assert!(cx.find("chat-gallery/video").is_some());
    assert_eq!(watched(&view), Some((CLIP.into(), Gallery, false)));
    cx.simulate_click("chat-gallery/close");
    cx.run_until_parked();
    assert!(cx.find("chat-gallery").is_none());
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
    cx.simulate_click("chat-gallery/close");
    cx.run_until_parked();
    assert_eq!(watched(&view), None);
    cx.simulate_click(&format!("{card}/play"));
    cx.run_until_parked();
    assert!(cx.find(&format!("{card}/video")).is_some());
    assert_eq!(watched(&view), Some((CLIP.into(), Card, false)));
    cx.simulate_click(&format!("{card}/screen"));
    cx.run_until_parked();
    assert!(cx.find("chat-gallery").is_none());
    assert_eq!(watched(&view), Some((CLIP.into(), Card, true)));
}

#[test]
fn a_phone_hands_a_messages_pictures_and_videos_to_the_device_viewer_from_either_tap() {
    use view::methods::FilePreview;
    for (files, tapped, selected) in [
        (vec![tape(), clip()], "chat-message-m4-gallery/1", 1),
        (vec![clip()], "chat-message-m4-block-0/screen", 0),
    ] {
        let named: Vec<String> = files.iter().map(|file| file.name.clone()).collect();
        let (mut cx, view, _) = opened_carrying(files);
        cx.host().never::<FilePreview>();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 640.);
        cx.run_until_parked();
        cx.simulate_click(tapped);
        cx.run_until_parked();
        let sent = cx.host().requests::<FilePreview>();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].selected, selected);
        let sent: Vec<String> = sent[0].files.iter().map(|file| file.name.clone()).collect();
        assert_eq!(sent, named);
        assert!(cx.find("chat-gallery").is_none());
        assert_eq!(watched(&view), None);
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
