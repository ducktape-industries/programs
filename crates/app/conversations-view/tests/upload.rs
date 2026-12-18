//! A picture posted from the composer over the fake node, the real chat, files and ownership
//! programs behind it, its commit answered with a prediction before its block lands: the post
//! names the snapshot files minted, and every app draws the picture from that one files address.
use chat::{Op, PostPolicy};
use conversations::Block;
use conversations_view::Conversation;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::{
    HostId, HostRandom, HostRoute, HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks,
    StoreGet, Submit, Submitted,
};
use view::rig::Network;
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

#[test]
fn a_posted_picture_names_a_snapshot_files_minted_and_every_app_draws_it_from_there() {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    net.seat::<conversations::Conversations>(conversations::PROGRAM);
    net.submit(net.me(), chat::PROGRAM, &Op::Discuss).unwrap();
    net.seat::<files::Files>(files::PROGRAM);
    net.host(files::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    let me = net.me();
    let room = Op::CreateChannel {
        channel_id: "general".into(),
        name: "General".into(),
        post_policy: PostPolicy::Open,
    };
    net.submit(me, chat::PROGRAM, &room).unwrap();
    net.device(&[("tape.png", &PNG)]);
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

    let draft = format!("draft-{}", general().place_key());
    let mut sender = app(&net);
    sender.simulate_click(&format!("{draft}/attach"));
    sender.run_until_parked();
    sender.simulate_focus(&format!("{draft}/editor"));
    sender.simulate_input(&format!("{draft}/editor"), "a picture");
    sender.simulate_field_key(&format!("{draft}/editor"), "enter");
    sender.run_until_parked();
    for op in held.take() {
        net.submit(me, files::PROGRAM, &op)
            .expect("the commit lands");
    }
    sender.simulate_resize(1000., 700.);
    sender.run_until_parked();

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
    let [row] = page.items.as_slice() else {
        panic!("one post: {:?}", page.items)
    };
    let Some(file) = row.blocks.iter().find_map(|block| match block {
        Block::Attachment(file) => Some(file.clone()),
        _ => None,
    }) else {
        panic!("the post carries the picture: {:?}", row.blocks)
    };
    let named = files::Query::Stat {
        path: file.path.clone(),
        at: Some(files::BlobId::Sha256(file.snapshot)),
    };
    let held: files::Reply = net
        .query(files::PROGRAM, &named)
        .expect("files minted the snapshot the post names");
    let files::Reply::Stat { entry, .. } = held else {
        panic!("a stat")
    };
    assert!(entry.is_some(), "files holds the file at that snapshot");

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
