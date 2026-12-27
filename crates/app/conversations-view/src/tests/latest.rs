//! Latest where a thread open below its message reaches the foot of the room: one stands there, and
//! goes to the thread's newest reply before the room's newest message.
use view::wire::{ListCommand, ListOffset};

use super::attachments::on_a_phone;
use super::frame::{asked_until_parked, timeline_commands};
use super::threads::{a_whole_page, list_of_shows, list_shows};
use super::*;

const AT_THE_ROOMS_FOOT: &str = "chat-jump-latest-button";
const AT_THE_THREADS_FOOT: &str = "chat-thread-jump-latest-button";
const THREAD: Pane = Pane::Thread(2);
const ROW_OF_THE_ROOT: usize = 1;

fn up_in_a_room_and_a_thread(
    touch: bool,
    rows_shown: std::ops::Range<usize>,
) -> (TestAppContext, Entity<Conversation>) {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(row(4, 7, "and a fourth"));
    let reply = |seq| MsgRow {
        thread: Some(2),
        ..row(seq, 8, "a reply")
    };
    talk.replies.borrow_mut().extend((5..=12).map(reply));
    let (mut cx, view) = a_whole_page(talk);
    if touch {
        on_a_phone(&mut cx);
    }
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    list_shows(&mut cx, rows_shown);
    list_of_shows(&mut cx, "chat-thread-below-2", 0..3);
    let stands_away = |pane| view.read(|chat| chat.latest_offered(pane));
    assert!(stands_away(Pane::Timeline) & stands_away(THREAD));
    (cx, view)
}

fn stand(cx: &TestAppContext) -> [bool; 2] {
    [AT_THE_ROOMS_FOOT, AT_THE_THREADS_FOOT].map(|button| cx.find(button).is_some())
}

fn scrolls_the_room(cx: &mut TestAppContext, button: &str) -> Vec<ListCommand> {
    cx.simulate_click(button);
    let mut asked = timeline_commands(cx);
    asked.extend(asked_until_parked(cx));
    let scrolls = |command: &ListCommand| {
        matches!(
            command,
            ListCommand::ScrollTo(_)
                | ListCommand::ScrollToEnd
                | ListCommand::ScrollToRevealItem(_)
        )
    };
    asked.into_iter().filter(scrolls).collect()
}

#[test]
fn a_thread_at_the_foot_of_the_room_and_the_room_share_one_latest_the_thread_first() {
    for touch in [false, true] {
        let (mut cx, view) = up_in_a_room_and_a_thread(touch, 0..2);
        assert_eq!(stand(&cx), [true, false]);
        let asked = scrolls_the_room(&mut cx, AT_THE_ROOMS_FOOT);
        let to_the_threads_foot = ListCommand::ScrollToRevealItem(ROW_OF_THE_ROOT);
        assert_eq!(asked.last(), Some(&to_the_threads_foot));
        assert!(!view.read(|chat| chat.latest_offered(THREAD)));
        assert!(view.read(|chat| chat.latest_offered(Pane::Timeline)));
        assert_eq!(stand(&cx), [true, false]);
        let asked = scrolls_the_room(&mut cx, AT_THE_ROOMS_FOOT);
        assert_eq!(asked.last(), Some(&ListCommand::ScrollToEnd));
    }
}

#[test]
fn a_thread_taller_than_the_room_is_brought_to_its_foot_and_not_to_its_first_message() {
    for touch in [false, true] {
        let the_root_alone = ROW_OF_THE_ROOT..ROW_OF_THE_ROOT + 1;
        let (mut cx, _view) = up_in_a_room_and_a_thread(touch, the_root_alone);
        let asked = scrolls_the_room(&mut cx, AT_THE_ROOMS_FOOT);
        let over_the_root = ListOffset {
            item_ix: ROW_OF_THE_ROOT - 1,
            offset_in_item: 0.,
        };
        let from_over_it_to_its_foot = [
            ListCommand::ScrollTo(over_the_root),
            ListCommand::ScrollToRevealItem(ROW_OF_THE_ROOT),
        ];
        assert!(asked.ends_with(&from_over_it_to_its_foot), "{asked:?}");
    }
}

#[test]
fn a_thread_above_the_foot_of_the_room_keeps_a_latest_of_its_own() {
    for touch in [false, true] {
        let (mut cx, view) = up_in_a_room_and_a_thread(touch, 0..3);
        assert_eq!(stand(&cx), [true, true]);
        cx.simulate_click(AT_THE_THREADS_FOOT);
        cx.run_until_parked();
        assert!(!view.read(|chat| chat.latest_offered(THREAD)));
        assert_eq!(stand(&cx), [true, false]);
        let asked = scrolls_the_room(&mut cx, AT_THE_ROOMS_FOOT);
        assert_eq!(asked.last(), Some(&ListCommand::ScrollToEnd));
    }
}
