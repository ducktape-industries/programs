//! A room that comes while a list shows it: its row comes in and the rows around it slide, on the
//! desktop's list and on the phone's, and a list first read or come back to stands still.
use super::archived::{answer, desk};
use super::*;

fn waits(cx: &TestAppContext, row: &str) -> Option<u32> {
    let motion = cx.interactivity(row).motion.as_ref();
    let motion = motion.unwrap_or_else(|| panic!("{row} moves where it stands"));
    assert!(motion.moves.is_some(), "{row} slides to a new place");
    assert!(motion.repeat.is_none(), "{row} comes to rest");
    motion.enter.as_ref().map(|enter| enter.timing.delay_ms)
}

fn settled(cx: &TestAppContext, head: &str) -> u32 {
    let motion = cx.interactivity(head).motion.as_ref().unwrap();
    let slide = &motion.moves.as_ref().unwrap().timing;
    slide.delay_ms + slide.duration_ms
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
        let clear = settled(&cx, head);
        assert_eq!(
            came,
            [Some(clear), Some(clear + view::design::STAGGER_MS)],
            "in turn"
        );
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

#[test]
fn the_direct_messages_head_makes_room_for_a_new_folder_and_its_first_channel() {
    for (touch, list, head) in [
        (false, "chat-sidebar", "chat-sidebar-dm-header"),
        (true, "chat-rooms", "chat-rooms-dms-head"),
    ] {
        let mut rooms = vec![channel("general", "General", 3), channel("dm-7-8", "dm", 1)];
        let (mut cx, _view) = desk(rooms.clone());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        super::folders::workspace(&cx);
        rooms.push(channel("infra", "Infra", 0));
        read_again(&mut cx, rooms);
        let clear = settled(&cx, head);
        assert_eq!(waits(&cx, &format!("{list}-folder-1")), Some(clear));
        assert_eq!(
            waits(&cx, &format!("{list}-channel-infra")),
            Some(clear + view::design::STAGGER_MS)
        );
    }
}
