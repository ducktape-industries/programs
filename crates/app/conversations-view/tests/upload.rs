//! A picture posted from the composer over the fake node and the real chat, conversations, files and
//! ownership: the post names the snapshot files minted, though predicted first, and every app draws
//! it from there. Attached again to a later message, its bytes are that message's own.
use chat::{Op, PostPolicy};
use conversations::message::Attachment;
use conversations::{Block, MsgRow};
use conversations_view::Conversation;
use rig::Network;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::{
    HostId, HostRandom, HostRoute, HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks,
    OpPut, StoreGet, Submit, Submitted,
};
use view::testing::TestAppContext;

const PNG: [u8; 24] = [
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0,
    96, 0, 0, 0, 96,
];

fn general() -> conversations::Address {
    conversations::Address::of(::chat::room("general"))
}

fn app(net: &Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    cx.host().handle::<StoreGet>(|_| Ok(None));
    cx.host().handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
    let _ = cx.host().stream::<LiveTracks>();
    let _ = cx.host().stream::<LivePublishTrack>();
    cx.host().never::<KeySign>();
    let mut minted = 0;
    cx.host().handle::<HostId>(move |prefix| {
        minted += 1;
        Ok(format!("{prefix}-{minted}"))
    });
    let session = cx.host().stream::<HostSession>();
    let visible = cx.host().stream::<HostVisible>();
    let route = cx.host().stream::<HostRoute>();
    cx.open::<Conversation>();
    cx.run_until_parked();
    session.send(net.session());
    visible.send(true);
    route.send(conversations::link::path(&general(), None).join("/"));
    cx.run_until_parked();
    cx
}

fn network() -> Network {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    net.seat::<conversations::Conversations>(conversations::PROGRAM);
    net.submit(net.me(), chat::PROGRAM, &Op::Discuss).unwrap();
    net.seat::<files::Files>(files::PROGRAM);
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    let room = Op::CreateChannel {
        channel_id: "general".into(),
        name: "General".into(),
        post_policy: PostPolicy::Open,
    };
    net.submit(net.me(), chat::PROGRAM, &room).unwrap();
    net.device(&[("tape.png", &PNG)]);
    net
}

fn field(name: &str) -> String {
    format!("draft-{}/{name}", general().place_key())
}

fn clicks(cx: &mut TestAppContext, on: &str) {
    cx.simulate_click(on);
    cx.run_until_parked();
}

fn attaches_from_the_device(cx: &mut TestAppContext) {
    clicks(cx, &field("attach"));
    clicks(cx, "chat-attach-device");
}

fn posts(cx: &mut TestAppContext, words: &str) {
    let editor = field("editor");
    cx.simulate_focus(&editor);
    cx.simulate_input(&editor, words);
    cx.simulate_field_key(&editor, "enter");
    cx.run_until_parked();
}

fn posted(net: &Network) -> Vec<MsgRow> {
    let roots = conversations::Query::Roots {
        at: general(),
        viewer: vec![],
        page: chat::PageRequest {
            after: None,
            limit: None,
        },
    };
    let conversations::Reply::Roots(page) = net.query(conversations::PROGRAM, &roots).unwrap()
    else {
        panic!("roots")
    };
    let mut rows = page.items;
    rows.sort_by_key(|row| row.seq);
    rows
}

fn picture_of(row: &MsgRow) -> Attachment {
    let mut files = row.blocks.iter().filter_map(|block| match block {
        Block::Attachment(file) => Some(file.clone()),
        _ => None,
    });
    (files.next()).unwrap_or_else(|| panic!("the post carries the picture: {:?}", row.blocks))
}

fn files_holds(net: &Network, file: &Attachment, at: Option<[u8; 32]>) -> bool {
    let named = files::Query::Stat {
        path: file.path.clone(),
        at: at.map(files::BlobId::Sha256),
    };
    let held: files::Reply = net
        .query(files::PROGRAM, &named)
        .expect("files answers at the snapshot asked");
    let files::Reply::Stat { entry, .. } = held else {
        panic!("a stat")
    };
    entry.is_some()
}

#[test]
fn a_posted_picture_names_a_snapshot_files_minted_and_every_app_draws_it_from_there() {
    let net = network();
    let held: Rc<RefCell<Vec<files::Op>>> = Rc::default();
    let holding = held.clone();
    let next = net.height() + 1;
    net.handle::<Submit<files::Files>>(move |op| {
        holding.borrow_mut().push(op);
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: next,
            output: abi::encode(&files::BlobId::Sha256([4; 32])),
        })
    });

    let mut sender = app(&net);
    attaches_from_the_device(&mut sender);
    posts(&mut sender, "a picture");
    for op in held.take() {
        net.submit(net.me(), files::PROGRAM, &op)
            .expect("the commit lands");
    }
    sender.simulate_resize(1000., 700.);
    sender.run_until_parked();

    let rows = posted(&net);
    let [row] = rows.as_slice() else {
        panic!("one post: {rows:?}")
    };
    let file = picture_of(row);
    assert!(
        files_holds(&net, &file, Some(file.snapshot)),
        "files holds the file at the snapshot the post names"
    );

    let picture = format!("chat-message-{}-block-1/picture", row.message_id);
    assert!(
        sender.find(&picture).is_some(),
        "the sender's own post: {:?}",
        sender.texts()
    );
    let other = app(&net);
    assert!(
        other.find(&picture).is_some(),
        "another app: {:?}",
        other.texts()
    );
}

#[test]
fn a_picture_attached_again_puts_no_byte_and_stays_when_the_first_message_is_deleted() {
    let net = network();
    let mut cx = app(&net);
    attaches_from_the_device(&mut cx);
    posts(&mut cx, "a picture");
    let first = posted(&net).remove(0);
    let theirs = picture_of(&first);
    let put = cx.host().requests::<OpPut>().len();
    assert_eq!(put, 1, "the device's bytes go up once");

    clicks(&mut cx, &field("attach"));
    let snapshot = abi::hex(&theirs.snapshot);
    clicks(
        &mut cx,
        &format!("chat-attach-kept/{snapshot}/{}", theirs.path),
    );
    cx.simulate_dismiss("chat-attach-overlay");
    cx.run_until_parked();
    posts(&mut cx, "the same again");
    let again = posted(&net).remove(1);
    let own = picture_of(&again);
    assert_eq!(own.name, theirs.name);
    assert_ne!(own.path, theirs.path);
    assert_eq!(cx.host().requests::<OpPut>().len(), put);

    let delete = conversations::Op::Delete {
        resource: general().resource,
        seq: first.seq,
    };
    net.submit(net.me(), conversations::PROGRAM, &delete)
        .expect("the first is deleted");
    assert!(files_holds(&net, &own, None));
    let other = app(&net);
    let picture = format!("chat-message-{}-block-1/picture", again.message_id);
    assert!(other.find(&picture).is_some(), "{:?}", other.texts());
}
