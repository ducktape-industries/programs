//! A device whose key is not in its account, over the fake node and a member the host holds: Chat
//! puts the key there as it opens, with nothing pressed and no signature asked beside the frame's.
use chat_view::Chat;
use rig::Network;
use view::methods::{HostSession, HostVisible, KeySign, LivePublishTrack, LiveTracks};
use view::testing::TestAppContext;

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

#[test]
fn a_device_whose_app_replaced_its_keys_enters_its_account_as_chat_opens_with_nothing_pressed() {
    let net = Network::new();
    net.seat::<chat::Chat>(chat::PROGRAM);
    let talk = net.seat::<conversations::Conversations>(conversations::PROGRAM);
    talk.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    net.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    net.init(chat::PROGRAM, &()).unwrap();
    let before = identity::Op::PublishDeviceEntry {
        kind: identity::DeviceKind::Person,
        program: chat::PROGRAM.into(),
        agreement_key: [1; 32],
        mls_signature_key: [2; 32],
        signature: Vec::new(),
    };
    net.submit(net.me(), identity::PROGRAM, &before).unwrap();
    assert_eq!(published(&net), Some([2; 32]));

    let mut cx = TestAppContext::new();
    net.back(&cx.host());
    let key = net.keeps_a_member(&cx.host());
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

    assert_eq!(published(&net), Some(key), "the key this device holds now");
    assert_eq!(founded(&net), [key], "alone, it is in its account at once");
    assert!(cx.host().requests::<KeySign>().is_empty());
}
