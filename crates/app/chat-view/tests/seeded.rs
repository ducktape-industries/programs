//! Chat over the fake node: the chain seeded through chat's own ops, what the
//! person sees read off it, another's post reaching the open room through
//! `program.changes`, and a composer post landing as the signed-in account.
// the view's tests: the notifier build (`--features notifier`) has no view
#![cfg(not(feature = "notifier"))]
use chat::{Op, PostPolicy};
use chat_view::Chat;
use conversations::Block;
use view::methods::{
    HostId, HostRandom, HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks, StoreGet,
};
use view::rig::Network;
use view::testing::TestAppContext;

fn minute(n: u64) -> u64 {
    1_790_000_000_000 + n * 60_000
}

fn post(net: &Network, who: u64, id: &str, text: &str) {
    net.submit(
        who,
        conversations::PROGRAM,
        &conversations::Op::Post {
            at: conversations::Address::in_thread(::chat::room("general"), None),
            message_id: id.into(),
            blocks: vec![Block::paragraph(text)],
            in_timeline: false,
        },
    )
    .unwrap();
}

#[test]
fn a_seeded_room_is_read_off_the_chain_and_a_post_comes_back_through_it() {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    net.seat::<conversations::Conversations>(conversations::PROGRAM);
    net.submit(net.me(), chat::PROGRAM, &Op::Discuss).unwrap();
    net.at(minute(0));
    let ada = net.person("ada");
    net.at(minute(1));
    net.submit(
        ada,
        chat::PROGRAM,
        &Op::CreateChannel {
            channel_id: "general".into(),
            name: "General".into(),
            post_policy: PostPolicy::Open,
        },
    )
    .unwrap();
    // the reader listens to general: one of the rooms its sidebar holds
    net.submit(
        net.me(),
        conversations::PROGRAM,
        &conversations::Op::Listen {
            resource: ::chat::room("general"),
            listening: true,
        },
    )
    .unwrap();
    net.at(minute(2));
    post(&net, ada, "m1", "hello from ada");
    net.at(minute(3));
    post(&net, net.me(), "m2", "and from me");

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
    cx.open::<Chat>();
    cx.run_until_parked();
    session.send(net.session());
    visible.send(true);
    cx.run_until_parked();
    assert!(cx.has_text("General"), "{:?}", cx.texts());
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    assert!(cx.has_text("hello from ada"), "{:?}", cx.texts());
    assert!(cx.has_text("and from me"));
    assert!(cx.has_text("ada"), "the author's name is identity's");

    net.at(minute(4));
    post(&net, ada, "m3", "ada again, while the room is open");
    cx.run_until_parked();
    assert!(
        cx.has_text("ada again, while the room is open"),
        "{:?}",
        cx.texts()
    );

    cx.simulate_input("draft-general/editor", "typed in the live test");
    net.at(minute(5));
    cx.simulate_click("draft-general/send");
    cx.run_until_parked();
    assert!(cx.has_text("typed in the live test"), "{:?}", cx.texts());
    let conversations::Reply::Roots(page) = net
        .query(
            conversations::PROGRAM,
            &conversations::Query::Roots {
                at: conversations::Address::of(::chat::room("general")),
                viewer: vec![],
                page: chat::PageRequest {
                    after: None,
                    limit: None,
                },
            },
        )
        .unwrap()
    else {
        panic!("roots")
    };
    assert_eq!(page.items.len(), 4);
    assert_eq!(page.items[0].text, "typed in the live test");
    assert_eq!(page.items[0].author, chat::Principal::Account(net.me()));
}
