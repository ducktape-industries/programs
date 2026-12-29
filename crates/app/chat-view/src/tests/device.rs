//! A device whose key is not in its account, over the fake node and a member the host holds: Chat
//! puts the key there as it opens, with nothing pressed and no signature asked beside the frame's; and
//! its notifier keeps the account's devices together with Chat closed.
use crate::Chat;
use crate::notifier::ChatNotices;
use rig::{KeptMember, Network};
use view::methods::{HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks};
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

/// Chat open on the device that keeps `member`, for whoever the network's app signs as.
fn opened(net: &Network, member: &KeptMember) -> TestAppContext {
    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    member.answers(&cx.host());
    cx.host().mints(0);
    let _ = cx.host().stream::<LiveTracks>();
    let _ = cx.host().stream::<LivePublishTrack>();
    let session = cx.host().stream::<HostSession>();
    let visible = cx.host().stream::<HostVisible>();
    cx.open::<Chat>();
    cx.run_until_parked();
    session.send(net.session());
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
    session.send(net.session());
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
