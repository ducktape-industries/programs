//! Where a newcomer starts: the room the network seats each new person in, once, on a device where
//! they opened none yet, and never over a link, a room opened before or one they left.
use super::*;
use std::collections::BTreeSet;
use view::methods::HostRoute;

const OPENED: &str = "reads/0102/opened";

fn seating_newcomers_in_general(cx: &TestAppContext, seated: &'static [&'static str]) {
    answer_both(&cx.host(), move |query| {
        Ok(match query {
            Asked::Chat(Query::NewcomersRoom) => {
                Answer::Chat(Reply::NewcomersRoom(Some("general".into())))
            }
            Asked::Chat(Query::Rooms { .. }) => {
                let rooms = ["general", "launch"].iter().map(|id| ChannelInfo {
                    seated: seated.contains(id),
                    ..channel(id, id, 3)
                });
                Answer::Rooms(page(rooms.collect()))
            }
            query => chat_reply(query),
        })
    });
}

fn started(
    touch: bool,
    prepare: impl FnOnce(&TestAppContext),
    linked: Option<&str>,
) -> (TestAppContext, Entity<Chat>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx);
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    prepare(&cx);
    let view = cx.open::<Chat>();
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 844.),
        false => cx.simulate_resize(1280., 800.),
    }
    if let Some(route) = linked {
        cx.host().stream::<HostRoute>().send(route.to_owned());
    }
    cx.run_until_parked();
    seat(&mut cx);
    (cx, view)
}

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
}

fn shown(view: &Entity<Chat>) -> Option<String> {
    view.read(|chat| chat.room.as_ref().map(|room| room.id.clone()))
}

fn asked_for_the_newcomers_room(cx: &TestAppContext) -> bool {
    let asked = cx.host().requests::<Ask<::chat::Chat>>();
    asked.contains(&Query::NewcomersRoom)
}

#[test]
fn a_newcomer_starts_in_the_room_they_are_seated_in_and_leaves_it_for_good() {
    for touch in [false, true] {
        let seated = |cx: &TestAppContext| seating_newcomers_in_general(cx, &["general"]);
        let (mut cx, view) = started(touch, seated, None);
        assert_eq!(shown(&view).as_deref(), Some("general"), "touch {touch}");
        let opened = BTreeSet::from(["general".to_owned()]);
        assert_eq!(cx.host().kept::<BTreeSet<String>>(OPENED), Some(opened));
        assert!(asked_for_the_newcomers_room(&cx));
        match touch {
            true => cx.simulate_back(),
            false => home(&mut cx, &view),
        }
        assert_eq!(shown(&view), None, "touch {touch}");
        moved(&mut cx);
        assert_eq!(shown(&view), None, "touch {touch}: they left it");
    }
}

#[test]
fn a_seat_that_lands_after_chat_opened_shows_the_room_then() {
    let unseated = |cx: &TestAppContext| seating_newcomers_in_general(cx, &[]);
    let (mut cx, view) = started(false, unseated, None);
    assert_eq!(shown(&view), None);
    seating_newcomers_in_general(&cx, &["general"]);
    moved(&mut cx);
    assert_eq!(shown(&view).as_deref(), Some("general"));
}

#[test]
fn a_reader_already_choosing_a_room_is_left_to_it() {
    let unseated = |cx: &TestAppContext| seating_newcomers_in_general(cx, &[]);
    let (mut cx, view) = started(true, unseated, None);
    cx.update(&view, |chat, _, cx| chat.begin_browse(cx));
    seating_newcomers_in_general(&cx, &["general"]);
    moved(&mut cx);
    assert_eq!(shown(&view), None);
}

#[test]
fn a_reader_who_opened_a_room_on_this_device_is_shown_the_list_as_before() {
    let before = |cx: &TestAppContext| {
        cx.host()
            .keep(OPENED, &BTreeSet::from(["launch".to_owned()]));
        seating_newcomers_in_general(cx, &["general", "launch"]);
    };
    let (cx, view) = started(false, before, None);
    assert_eq!(shown(&view), None);
    assert!(!asked_for_the_newcomers_room(&cx));
}

#[test]
fn a_reader_a_link_brought_stays_where_it_led() {
    let seated = |cx: &TestAppContext| seating_newcomers_in_general(cx, &["general", "launch"]);
    let (mut cx, view) = started(false, seated, Some("launch"));
    assert_eq!(shown(&view).as_deref(), Some("launch"));
    moved(&mut cx);
    assert_eq!(shown(&view).as_deref(), Some("launch"));
    assert!(!asked_for_the_newcomers_room(&cx));
}
