//! A room that comes while a list shows it: its row comes in and the rows around it slide, on the
//! desktop's list and on the phone's, and a list first read or come back to stands still.
use super::archived::{answer, desk};
use super::*;

fn waits(cx: &TestAppContext, row: &str) -> Option<u32> {
    let motion = cx.interactivity(row).motion.as_ref();
    let motion = motion.unwrap_or_else(|| panic!("{row} moves where it stands"));
    assert!(motion.layout.is_some(), "{row} slides to a new place");
    assert!(motion.repeat.is_none(), "{row} comes to rest");
    motion.enter.as_ref().map(|enter| enter.timing.delay_ms)
}

fn read_again(cx: &mut TestAppContext, rooms: Vec<ChannelInfo>) {
    answer(cx, rooms);
    cx.host().stand::<::chat::Chat>().moved();
    cx.run_until_parked();
}

#[test]
fn a_room_that_comes_while_the_list_shows_comes_in_and_the_others_slide() {
    let lists = [
        (false, "chat-sidebar", "chat-sidebar-dm-header"),
        (true, "chat-rooms", "chat-rooms-dms-head"),
    ];
    for (touch, list, head) in lists {
        let mut rooms = vec![channel("general", "General", 3), channel("dm-7-8", "dm", 1)];
        let (mut cx, view) = desk(rooms.clone());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let row = |room: &str| format!("{list}-channel-{room}");
        assert_eq!(waits(&cx, &row("general")), None, "read with the list");
        rooms.extend([channel("infra", "Infra", 0), channel("ops", "Ops", 0)]);
        read_again(&mut cx, rooms.clone());
        assert_eq!(waits(&cx, &row("general")), None);
        assert_eq!(waits(&cx, head), None, "the head under them slides");
        let mut came = ["infra", "ops"].map(|room| waits(&cx, &row(room)));
        came.sort();
        assert_eq!(came, [Some(0), Some(view::design::STAGGER_MS)], "in turn");
        cx.simulate_click(&row("general"));
        cx.run_until_parked();
        assert!(cx.find(&row("infra")).is_none(), "the room is drawn alone");
        rooms.push(channel("random", "Random", 0));
        read_again(&mut cx, rooms);
        home(&mut cx, &view);
        for room in ["general", "infra", "ops", "random"] {
            assert_eq!(waits(&cx, &row(room)), None, "come back to, {room} stands");
        }
    }
}
