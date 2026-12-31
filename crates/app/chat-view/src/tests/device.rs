//! A device whose key is not in its account, over the fake node and a member the host holds: Chat
//! puts the key there as it opens, with nothing pressed and no signature asked beside the frame's; and
//! its notifier keeps the account's devices together with Chat closed. And how often a device far from
//! its node has to ask it before a sealed room's posts are read.
use super::frame::{answered, asked, given};
use crate::Chat;
use crate::notifier::ChatNotices;
use conversation::frame::{
    self as talk, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened,
};
use conversations::Block;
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
        chain_id: format!("{}#0a1b2c3d", net.chain_id()),
        ..net.session()
    }
}

/// Chat open on the device that keeps `member`, for whoever the network's app signs as.
fn opened(net: &Network, member: &KeptMember) -> TestAppContext {
    opened_in(TestAppContext::new(), net, member)
}

fn opened_in(mut cx: TestAppContext, net: &Network, member: &KeptMember) -> TestAppContext {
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
        InRoom::pressed(opened(net, member), net, with)
    }

    fn pressed(mut cx: TestAppContext, net: &Network, with: u64) -> InRoom {
        cx.simulate_click(&format!("chat-sidebar-dm-{with}"));
        cx.run_until_parked();
        InRoom {
            cx,
            id: chat::dm_channel_id(net.me(), with),
            asks: 0,
        }
    }

    /// The room pressed once the app of this device started again, far from its node.
    fn pressed_far_away(self, net: &Network, member: &KeptMember, with: u64) -> InRoom {
        let again = TestAppContext::new();
        again.host().share_store(&self.cx.host());
        drop(self);
        let again = opened_in(again, net, member);
        again.host().far_away();
        InRoom::pressed(again, net, with)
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

    fn open(&self, seq: u64) -> Vec<u8> {
        talk::encode(&SealedOpen {
            at: crate::place::in_thread(&self.id, None),
            seqs: vec![seq],
        })
    }

    fn first_post(&mut self) -> Option<Vec<Block>> {
        let answer = self.asks(SEALED_OPEN, self.open(1));
        said_in(&answer)
    }

    /// The post at `seq`, after so many rounds to a node far away.
    fn post_after(&mut self, seq: u64) -> (usize, Option<Vec<Block>>) {
        self.asks += 1;
        let (ask, open) = (self.asks, self.open(seq));
        let mut answer = asked(&mut self.cx, ask, SEALED_OPEN, open);
        let mut rounds = 0;
        while answer.is_none() {
            self.cx.host().round();
            self.cx.run_until_parked();
            rounds += 1;
            answer = answered(&self.cx, ask);
        }
        (rounds, answer.and_then(|answer| said_in(&answer)))
    }
}

fn said_in(answer: &[u8]) -> Option<Vec<Block>> {
    let opened = talk::decode::<SealedOpened>(answer).expect("the posts decode");
    opened.rows.into_iter().find_map(|(_, said)| said)
}

fn direct_to(counterpart: u64) -> chat::Op {
    chat::Op::CreateDmChannel {
        counterpart,
        name: "dm".into(),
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
    net.submit(ada, chat::PROGRAM, &direct_to(bo)).unwrap();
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

#[test]
fn far_from_the_node_a_sealed_room_opens_what_it_kept_at_once_and_what_is_new_in_one_round() {
    let net = network();
    let (ada, bo) = (net.me(), net.person("bo"));
    net.sits(bo);
    let member = net.a_member();
    drop(opened(&net, &member));
    net.sits(ada);
    net.submit(ada, chat::PROGRAM, &direct_to(bo)).unwrap();
    let mut hers = InRoom::entered(&net, &net.a_member(), bo);
    hers.says("hello");
    net.sits(bo);
    let mut his = InRoom::entered(&net, &member, ada);
    assert_eq!(his.first_post(), Some(vec![Block::paragraph("hello")]));
    net.sits(ada);
    hers.says("are you there");

    net.sits(bo);
    let mut his = his.pressed_far_away(&net, &member, ada);
    let kept = (0, Some(vec![Block::paragraph("hello")]));
    assert_eq!(his.post_after(1), kept);
    let new = (1, Some(vec![Block::paragraph("are you there")]));
    assert_eq!(his.post_after(2), new);
}
