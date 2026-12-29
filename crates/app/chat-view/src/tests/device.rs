//! A device whose key is not in its account, over the fake node and a member the host holds: Chat
//! puts the key there as it opens, with nothing pressed and no signature asked beside the frame's; and
//! its notifier keeps the account's devices together with Chat closed.
use super::frame::{asked, given};
use crate::Chat;
use crate::notifier::ChatNotices;
use conversations::Block;
use conversations::frame::{
    self as talk, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened,
};
use rig::{KeptMember, Network};
use view::methods::{
    FrameAnswer, HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks, Session,
};
use view::testing::{TestAppContext, TestNotifier};

fn published(net: &Network) -> Option<[u8; 32]> {
    let asked = identity::Query::DeviceEntry {
        key: net.key_of(net.me()),
        program: chat::PROGRAM.into(),
    };
    let answered = net.query(identity::PROGRAM, &asked).unwrap();
    let identity::Reply::Device(device) = answered else {
        panic!("another question was answered");
    };
    device.map(|device| device.entries[0].mls_signature_key)
}

fn founded(net: &Network) -> Vec<[u8; 32]> {
    let asked = identity::Query::DeviceGroup {
        program: chat::PROGRAM.into(),
        account: net.me(),
    };
    let answered = net.query(identity::PROGRAM, &asked).unwrap();
    let identity::Reply::DeviceGroup(group) = answered else {
        panic!("another question was answered");
    };
    let leaves = group.map(|group| group.leaves).unwrap_or_default();
    leaves
        .into_iter()
        .flatten()
        .map(|leaf| leaf.mls_signature_key)
        .collect()
}

fn network() -> Network {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    let talk = net.seat::<conversations::Conversations>(conversations::PROGRAM);
    talk.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    net.init(chat::PROGRAM, &()).unwrap();
    net
}

/// The session of the network's app, whose chain has the name of a founded one: the room's
/// conversation is drawn by its link, and a chain with no salt in its name has none.
fn session_of(net: &Network) -> Session {
    Session {
        chain_id: "live#0a1b2c3d".into(),
        ..net.session()
    }
}

/// Chat open on the device that keeps `member`, for whoever the network's app signs as.
fn opened(net: &Network, member: &KeptMember) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    member.answers(&cx.host());
    cx.host().mints(0);
    let _ = cx.host().stream::<LiveTracks>();
    let _ = cx.host().stream::<LivePublishTrack>();
    cx.host().handle::<FrameAnswer>(|_| Ok(()));
    let session = cx.host().stream::<HostSession>();
    let visible = cx.host().stream::<HostVisible>();
    cx.open::<Chat>();
    cx.run_until_parked();
    session.send(session_of(net));
    visible.send(true);
    cx.run_until_parked();
    cx
}

/// What the app of the device that keeps `member` runs with Chat closed.
fn closed(net: &Network, member: &KeptMember) {
    let mut notifier = TestNotifier::<ChatNotices>::new();
    net.back(&notifier.host());
    member.answers(&notifier.host());
    notifier.start();
    let session = notifier.host().stream::<HostSession>();
    session.send(session_of(net));
    notifier.run_until_parked();
}

#[test]
fn a_new_device_is_let_into_its_account_with_chat_closed_on_both() {
    let net = network();
    let older = (net.key_of(net.me()), net.a_member());
    closed(&net, &older.1);
    assert!(founded(&net).is_empty(), "nobody opened Chat yet");
    drop(opened(&net, &older.1));
    assert_eq!(founded(&net), [older.1.signature_key()]);

    let newer = (net.another_key(net.me()), net.a_member());
    for (key, member) in [&newer, &older] {
        net.sign_with(key);
        closed(&net, member);
    }
    let both = [&older, &newer].map(|(_, member)| member.signature_key());
    assert_eq!(founded(&net), both);
}

#[test]
fn a_device_whose_app_replaced_its_keys_enters_its_account_as_chat_opens_with_nothing_pressed() {
    let net = network();
    let before = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: chat::PROGRAM.into(),
        agreement_key: [1; 32],
        mls_signature_key: [2; 32],
        signature: Vec::new(),
    };
    net.submit(net.me(), identity::PROGRAM, &before).unwrap();
    assert_eq!(published(&net), Some([2; 32]));

    let member = net.a_member();
    let cx = opened(&net, &member);

    let key = member.signature_key();
    assert_eq!(published(&net), Some(key), "the key this device holds now");
    assert_eq!(founded(&net), [key], "alone, it is in its account at once");
    assert!(cx.host().requests::<KeySign>().is_empty());
}

/// A room sealed between two people, which one of them has open.
struct InRoom {
    cx: TestAppContext,
    id: String,
    asks: u64,
}

impl InRoom {
    fn entered(net: &Network, member: &KeptMember, with: u64) -> InRoom {
        let mut cx = opened(net, member);
        cx.simulate_click(&format!("chat-sidebar-dm-{with}"));
        cx.run_until_parked();
        InRoom {
            cx,
            id: chat::dm_channel_id(net.me(), with),
            asks: 0,
        }
    }

    fn asks(&mut self, kind: &str, body: Vec<u8>) -> Vec<u8> {
        self.asks += 1;
        let answer = asked(&mut self.cx, self.asks, kind, body);
        answer.unwrap_or_else(|| panic!("{kind} has no answer: {:?}", self.cx.texts()))
    }

    fn says(&mut self, text: &str) {
        let post = PostAsk {
            at: crate::place::in_thread(&self.id, None),
            message_id: text.replace(' ', "-"),
            blocks: vec![Block::paragraph(text)],
            in_timeline: false,
            files: Default::default(),
        };
        let answer = self.asks(POST, talk::encode(&post));
        assert_eq!(talk::decode::<Posted>(&answer), Some(Posted::Taken));
    }

    fn first_post(&mut self) -> Option<Vec<Block>> {
        let open = SealedOpen {
            at: crate::place::in_thread(&self.id, None),
            seqs: vec![1],
        };
        let answer = self.asks(SEALED_OPEN, talk::encode(&open));
        let opened = talk::decode::<SealedOpened>(&answer).expect("the posts decode");
        opened.rows.into_iter().find_map(|(_, said)| said)
    }
}

/// The post of a room its reader's older device was in, as their new one reads it once the older one
/// ran with Chat closed. The new one asks for it again only where chat says the room's seal moved, as
/// the conversation drawn in it does.
fn read_once_the_older_one_ran(before: impl FnOnce(&mut InRoom)) -> Option<Vec<Block>> {
    let net = network();
    let (ada, bo) = (net.me(), net.person("bo"));
    net.sits(bo);
    drop(opened(&net, &net.a_member()));
    net.sits(ada);
    let direct = chat::Op::CreateDmChannel {
        counterpart: bo,
        name: "dm".into(),
    };
    net.submit(ada, chat::PROGRAM, &direct).unwrap();
    let older = (net.key_of(ada), net.a_member());
    InRoom::entered(&net, &older.1, bo).says("hello");

    let new = net.another_key(ada);
    net.sign_with(&new);
    let mut phone = InRoom::entered(&net, &net.a_member(), bo);
    let mut read = phone.first_post();
    assert_eq!(read, None, "the older one shared nothing yet");
    before(&mut phone);
    for _ in 0..2 {
        let seal = given(&phone.cx).seal;
        net.sign_with(&older.0);
        closed(&net, &older.1);
        net.sign_with(&new);
        phone.cx.run_until_parked();
        if given(&phone.cx).seal != seal {
            read = phone.first_post();
        }
    }
    read
}

#[test]
fn a_new_device_opens_the_room_in_view_with_chat_closed_on_the_older_one() {
    let read = read_once_the_older_one_ran(|_| {});
    assert_eq!(read, Some(vec![Block::paragraph("hello")]));
}

#[test]
fn a_new_device_opens_what_came_before_in_a_room_it_wrote_in_first() {
    let read = read_once_the_older_one_ran(|phone| phone.says("from the phone"));
    assert_eq!(read, Some(vec![Block::paragraph("hello")]));
}
