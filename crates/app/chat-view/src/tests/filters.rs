//! A room's tag filters: chips only where its `filters` meta names tags, and a picked chip is the
//! tag chat hands conversations-view (`Given::tag`) while All hands none, on the desktop and on the
//! phone.
use super::*;

fn tagged_general() -> Vec<ChannelInfo> {
    let mut general = channel("general", "General", 3);
    general
        .meta
        .insert("filters".into(), "node, #app,,node".into());
    vec![general, channel("dm-7-8", "dm", 1)]
}

fn serve(cx: &TestAppContext) {
    let rooms = tagged_general();
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(rooms.clone())),
            query => chat_reply(query),
        })
    });
}

fn desk() -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    serve(&cx);
    let view = cx.open::<Chat>();
    seat(&mut cx);
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    (cx, view)
}

fn pick(cx: &mut TestAppContext, chip: &str) {
    cx.simulate_click(chip);
    cx.run_until_parked();
}

fn tag(cx: &TestAppContext) -> Option<String> {
    super::frame::given(cx).tag
}

#[test]
fn a_room_without_the_meta_draws_no_chips_and_hands_no_tag() {
    let (cx, _view) = opened();
    assert!(cx.find("chat-room-filters").is_none());
    assert!(cx.find("chat-filter-all").is_none());
    assert_eq!(tag(&cx), None);
}

#[test]
fn a_chip_hands_its_tag_and_all_hands_none() {
    let (mut cx, view) = desk();
    assert_eq!(view.read(|chat| chat.room_filters()), ["node", "app"]);
    assert!(cx.find("chat-filter-all").is_some());
    assert!(cx.has_text("#node"), "{:?}", cx.texts());
    assert!(cx.has_text("#app"), "{:?}", cx.texts());
    assert_eq!(tag(&cx), None, "All hands no tag");
    pick(&mut cx, "chat-filter-node");
    assert_eq!(tag(&cx).as_deref(), Some("node"));
    pick(&mut cx, "chat-filter-app");
    assert_eq!(tag(&cx).as_deref(), Some("app"));
    pick(&mut cx, "chat-filter-all");
    assert_eq!(tag(&cx), None);
}

#[test]
fn a_thread_opening_below_on_a_reply_lets_the_tag_go_and_one_opened_by_its_root_keeps_it() {
    let (mut cx, view) = desk();
    cx.update(&view, |chat, _, cx| {
        chat.threads_open.open = crate::threads_open::ThreadsOpen::BelowTheirMessage;
        cx.notify();
    });
    pick(&mut cx, "chat-filter-node");
    super::frame::thread_asked(&mut cx, 2, None);
    assert_eq!(tag(&cx).as_deref(), Some("node"));
    super::frame::thread_asked(&mut cx, 2, Some(3));
    assert_eq!(tag(&cx), None, "its root may carry no such tag");
}

#[test]
fn a_restored_view_opens_on_all() {
    let (mut cx, view) = desk();
    pick(&mut cx, "chat-filter-node");
    assert!(view.read(|chat| chat.filtered().is_some()));
    let (_restored, back) = restored(&cx);
    assert!(back.read(|chat| chat.filtered().is_none()));
}

#[test]
fn the_phone_draws_the_chips_over_its_room_and_filters_by_them() {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    serve(&cx);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let _view = cx.open::<Chat>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    seat(&mut cx);
    cx.simulate_click("chat-rooms-channel-general");
    cx.run_until_parked();
    assert!(cx.find("chat-room-filters").is_some());
    assert!(cx.has_text("node"), "{:?}", cx.texts());
    assert!(!cx.has_text("#node"), "a finger's chips name the bare tag");
    pick(&mut cx, "chat-filter-node");
    assert_eq!(tag(&cx).as_deref(), Some("node"));
}

#[test]
fn a_picked_tag_the_meta_drops_goes_back_to_all() {
    let (mut cx, view) = desk();
    pick(&mut cx, "chat-filter-app");
    assert!(view.read(|chat| chat.filtered().is_some()));
    let mut general = channel("general", "General", 3);
    general.meta.insert("filters".into(), "node".into());
    cx.update(&view, |chat, _, cx| {
        chat.channels = Loadable::Ready(vec![general, channel("dm-7-8", "dm", 1)]).into();
        chat.settle_filter(cx);
        chat.settle(crate::settle::Moved::CHANNELS, cx);
    });
    cx.run_until_parked();
    assert!(view.read(|chat| chat.filtered().is_none()));
    assert!(cx.find("chat-filter-app").is_none());
    assert_eq!(tag(&cx), None, "the room's own timeline");
}
