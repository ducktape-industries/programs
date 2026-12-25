//! What the list of rooms costs: the rows in sight drawn however many rooms there are, and nothing
//! asked for it while a room hides it.
use super::archived::{answer, desk};
use super::*;

#[test]
fn a_long_list_draws_no_more_rows_than_a_short_one() {
    let drawn = |rooms: u64, list: &str, touch: bool| {
        let channels = (0..rooms).map(|n| channel(&format!("c{n:04}"), &format!("Room {n}"), 0));
        let directs = (0..rooms).map(|n| channel(&chat::dm_channel_id(7, 100 + n), "dm", 0));
        let (mut cx, _) = desk(channels.chain(directs).collect());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let rows = keys_in(&cx, list).into_iter();
        let rows = rows.filter(|key| key.contains("-channel-c") | key.contains("-dm-1"));
        rows.count()
    };
    for (list, touch) in [("chat-sidebar", false), ("chat-rooms", true)] {
        let few = drawn(60, list, touch);
        assert!(few > 0);
        assert_eq!(few, drawn(600, list, touch), "{list}");
    }
}

#[test]
fn a_list_a_room_hides_asks_nothing_and_shows_what_came_meanwhile() {
    let mut rooms = vec![channel("general", "General", 3), channel("dm-7-8", "dm", 1)];
    let (mut cx, view) = desk(rooms.clone());
    let order_asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
        let asked = asked.into_iter();
        let asked = asked.filter(|query| matches!(query, conversations::Query::SpokenAt { .. }));
        asked.count()
    };
    cx.simulate_click("chat-sidebar-channel-general");
    cx.run_until_parked();
    let before = order_asked(&cx);
    rooms.extend([channel("infra", "Infra", 0), channel("dm-7-10", "dm", 0)]);
    answer(&cx, rooms);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
    assert_eq!(order_asked(&cx), before);
    home(&mut cx, &view);
    cx.run_until_parked();
    assert!(order_asked(&cx) > before);
    for row in ["chat-sidebar-channel-infra", "chat-sidebar-dm-10"] {
        assert!(cx.find(row).is_some(), "{row}: {:?}", cx.texts());
    }
}
