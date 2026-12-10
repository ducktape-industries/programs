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
        files::Query::Stat { path, .. } => {
            let node = files::Node::File {
                file: BlobId::Sha256(OBJECT),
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
        query => panic!("unexpected files query: {query:?}"),
    }
}

fn files_host(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Ask<files::Files>>(|query| Ok(files_reply(query)));
    cx.host().handle::<BlobGet>(|id| Ok(stored(&id)));
}

fn with_a_picture() -> Vec<MsgRow> {
    let picture = conversations::Block::Attachment(conversations::message::Attachment {
        path: TAPE.into(),
        snapshot: SNAPSHOT,
        name: "tape.png".into(),
        size: 3,
        content_type: "image/png".into(),
    });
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
