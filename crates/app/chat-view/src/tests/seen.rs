//! The seen record a pane hears another pane of the device wrote: it draws and writes only when a
//! head in it rose, and no pane trims the rooms only another pane lists.
use super::*;
use std::collections::BTreeMap;
use view::methods::{StoreChanges, StoreSet};

fn open_general() -> (TestAppContext, String) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    answer_both(
        &cx.host(),
        rooms_alone(|query| {
            Ok(match query {
                Asked::Chat(Query::Channels { .. }) => Answer::Rooms(page(vec![
                    channel("general", "General", ROOM_ROWS as u64),
                    channel("random", "Random", 40),
                ])),
                Asked::Talk(conversations::Query::Roots {
                    at:
                        conversations::Address {
                            resource: conversations::Resource { id: channel_id, .. },
                            ..
                        },
                    ..
                }) if channel_id == "general" => {
                    Answer::Talk(conversations::Reply::Roots(::chat::PageResponse {
                        height: 1,
                        items: (1..=ROOM_ROWS as u64).map(marked_row).collect(),
                        next: Some(vec![1]),
                    }))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.simulate_resize(1200., 800.);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    cx.simulate_range("chat-message-list", ROOM_ROWS - 20..ROOM_ROWS);
    cx.run_until_parked();
    let key = view.read(|chat| crate::read::seen_key(&chat.session.signer));
    (cx, key)
}

fn held(cx: &TestAppContext, key: &str) -> BTreeMap<String, u64> {
    cx.host()
        .kept::<BTreeMap<String, u64>>(key)
        .unwrap_or_default()
}

fn heard(cx: &mut TestAppContext, key: &str, seen: &BTreeMap<String, u64>) -> (bool, usize) {
    let sets = |cx: &TestAppContext| {
        (cx.host().requests::<StoreSet>().iter())
            .filter(|(set, _)| set == key)
            .count()
    };
    let before = sets(cx);
    cx.reports();
    cx.host().keep(key, seen);
    cx.host().stream::<StoreChanges>().send(key.to_owned());
    cx.run_until_parked();
    let drew = cx.reports().iter().any(|tick| tick.rendered);
    (drew, sets(cx) - before)
}

#[test]
fn a_seen_record_already_held_draws_and_writes_nothing() {
    let (mut cx, key) = open_general();
    let kept = held(&cx, &key);
    assert!(
        kept.contains_key("general"),
        "the pane wrote the room it shows: {kept:?}"
    );
    assert_eq!(heard(&mut cx, &key, &kept), (false, 0));
}

#[test]
fn a_head_another_pane_saw_redraws_and_is_not_written_back() {
    let (mut cx, key) = open_general();
    let mut kept = held(&cx, &key);
    kept.insert("random".into(), 40);
    assert_eq!(heard(&mut cx, &key, &kept), (true, 0));
    assert_eq!(held(&cx, &key), kept);
}

#[test]
fn a_room_only_another_pane_lists_stays_in_the_record() {
    let (mut cx, key) = open_general();
    let mut kept = held(&cx, &key);
    kept.insert("elsewhere".into(), 7);
    assert_eq!(heard(&mut cx, &key, &kept), (true, 0));
    assert_eq!(held(&cx, &key), kept);
}
