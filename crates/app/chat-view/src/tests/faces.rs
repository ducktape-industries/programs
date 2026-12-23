//! Each person's picture is their face wherever chat draws one, read once
//! per blob from identity's cards: a message's author, a direct room's
//! person, and on the phone the reader's own face on the rooms page.
use super::*;
use view::methods::BlobGet;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x60\0\0\0\x60";

fn blob(byte: u8) -> String {
    format!("sha256:{}", format!("{byte:02x}").repeat(32))
}

fn card(number: u64) -> identity::Account {
    let mut account = (roster().into_iter())
        .find(|account| account.number == number)
        .expect("a roster account");
    account.card.avatar = Some(abi::BlobId::Sha256([number as u8; 32]));
    account
}

fn pictured(touch: bool) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host().handle::<Ask<Identity>>(|query| match query {
        identity::Query::List { .. } => Ok(identity::Reply::Accounts(identity::PageResponse {
            height: 1,
            items: vec![card(7), card(8)],
            next: None,
        })),
        identity::Query::Narrowed { .. } => Ok(none_narrowed()),
        identity::Query::Device { .. } => Ok(identity::Reply::Device(None)),
        identity::Query::Devices { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
        identity::Query::DeviceEntry { .. } => Ok(identity::Reply::Device(None)),
        identity::Query::DeviceEntries { .. } => Ok(identity::Reply::Devices(page(Vec::new()))),
        identity::Query::Generation { .. } => Err(view::host::Error::new(
            "unsupported",
            "this network keeps no device generations",
        )),
        query => panic!("unexpected identity query: {query:?}"),
    });
    cx.host().handle::<BlobGet>(|_| Ok(Some(PNG.to_vec())));
    let view = cx.open::<Chat>();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

fn holds_picture(node: &wire::Node) -> bool {
    matches!(node, wire::Node::Image { fallback: true, .. })
        || node.children().iter().any(holds_picture)
}

fn pictured_at(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key).is_some_and(holds_picture)
}

fn read_once(cx: &TestAppContext) {
    let mut reads = cx.host().requests::<BlobGet>();
    reads.sort();
    assert_eq!(reads, [blob(7), blob(8)], "each picture read once");
}

#[test]
fn on_a_phone_the_rooms_page_leads_with_the_readers_picture() {
    let (mut cx, _) = pictured(true);
    assert!(
        pictured_at(&cx, "chat-rooms-page-account"),
        "{:?}",
        cx.texts()
    );
    assert!(pictured_at(&cx, "chat-rooms-dm-8"), "the dm's person");
    cx.simulate_click("chat-rooms-dm-8");
    cx.run_until_parked();
    assert!(pictured_at(&cx, "chat-room-avatar"), "over the direct room");
    read_once(&cx);
}
