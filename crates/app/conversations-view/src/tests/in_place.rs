//! What a reader opens where a list rests at its end: pressed in the upper half of its pane it opens
//! down from there, lower down the list keeps its end. A list's last commands stand in the frames
//! that give it none, so a new revision alone says it was told something.
use super::threads::list_rests_at_its_end;
use super::*;
use view::wire::gpui::{KeyboardClickEvent, MouseClickEvent, MouseUpEvent};
use view::wire::{Event, ListCommand, Node};

const TIMELINE: &str = "chat-timeline";
const REPLIES: &str = "chat-thread-below-2-replies";

fn details() -> Vec<conversations::Block> {
    vec![conversations::Block::Details {
        summary: Vec::new(),
        blocks: vec![conversations::Block::paragraph("line one")],
    }]
}

fn given_last(cx: &TestAppContext, list: &str) -> (u64, Vec<ListCommand>) {
    let Some(Node::List {
        revision, commands, ..
    }) = list_in(cx.node(list))
    else {
        panic!("{list} holds a list");
    };
    (*revision, commands.clone())
}

fn pressed_at(y: f32) -> view::Point<Pixels> {
    view::Point {
        x: px(40.),
        y: px(y),
    }
}

fn by_hand(y: f32) -> ClickEvent {
    ClickEvent::Mouse(MouseClickEvent {
        down: Default::default(),
        up: MouseUpEvent {
            position: pressed_at(y),
            ..Default::default()
        },
    })
}

fn by_the_keys(y: f32) -> ClickEvent {
    ClickEvent::Keyboard(KeyboardClickEvent {
        bounds: Bounds {
            origin: pressed_at(y),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn lets_go_of_its_end(
    cx: &mut TestAppContext,
    (key, click): (&str, ClickEvent),
    lists: &[&str],
) -> Vec<bool> {
    let handler = cx.interactivity(key).on_click.expect("it is pressed");
    let event = (&click).into();
    let obeyed = obeyed(cx, lists);
    let_go_since(cx, obeyed, vec![Event::Click { handler, event }], lists)
}

fn obeyed(cx: &TestAppContext, lists: &[&str]) -> Vec<u64> {
    lists.iter().map(|list| given_last(cx, list).0).collect()
}

fn let_go_since(
    cx: &mut TestAppContext,
    mut obeyed: Vec<u64>,
    mut events: Vec<Event>,
    lists: &[&str],
) -> Vec<bool> {
    let mut let_go = vec![false; lists.len()];
    loop {
        let report = cx.tick(std::mem::take(&mut events));
        for (at, list) in lists.iter().enumerate() {
            let (revision, commands) = given_last(cx, list);
            let is_new = std::mem::replace(&mut obeyed[at], revision) != revision;
            let_go[at] |= is_new & commands.contains(&ListCommand::PauseFollowingTail);
        }
        let is_parked = !report.busy & (report.requests == 0);
        if is_parked {
            return let_go;
        }
    }
}

fn in_a_window(cx: &mut TestAppContext, touch: bool) {
    cx.simulate_touch(touch);
    cx.simulate_resize(800., 600.);
    cx.run_until_parked();
}

#[test]
fn what_opens_in_the_upper_half_of_a_room_at_its_end_opens_down_from_the_press() {
    let summary = "chat-message-m4-block-0-summary";
    for touch in [false, true] {
        let in_a_room = || {
            let talk = Talk::new();
            talk.rows.borrow_mut().push(MsgRow {
                blocks: details(),
                ..row(4, 8, "")
            });
            let (mut cx, ..) = open_on(talk, |_| {});
            in_a_window(&mut cx, touch);
            cx
        };
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(290.)), &[TIMELINE]),
            [true]
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(310.)), &[TIMELINE]),
            [false],
            "what stands over it makes room, as it does for a message that comes"
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(100.)), &[TIMELINE]),
            [false],
            "it shuts"
        );
        let mut cx = in_a_room();
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_the_keys(100.)), &[TIMELINE]),
            [false],
            "the keys press at no place"
        );
        assert!(cx.has_text("line one"), "{:?}", cx.texts());
    }
}

#[test]
fn an_edit_begun_in_the_upper_half_leaves_what_was_read_where_it_is() {
    let (mode, id) = (crate::Mode::Editing, "edited");
    for (y, stays) in [(290., true), (310., false)] {
        let (mut cx, view, _) = opened();
        in_a_window(&mut cx, false);
        let before = obeyed(&cx, &[TIMELINE]);
        cx.update(&view, |chat, window, cx| {
            let from = crate::Spot::Window((40., y));
            chat.open_menu(Pane::Timeline, 1, mode, from, window, cx);
            cx.notify();
        });
        let let_go = let_go_since(&mut cx, before, Vec::new(), &[TIMELINE]);
        assert_eq!(let_go, [stays], "{y}");
        assert!(cx.find("chat-message-editing").is_some());
        let motion = cx.interactivity(id).motion.as_deref();
        let unfolds = motion.is_some_and(|motion| motion.height.is_some());
        assert_eq!(
            unfolds, !stays,
            "over a list that stays, it is there at once"
        );
    }
}

#[test]
fn a_thread_in_its_box_judges_a_press_by_its_own_halves() {
    let summary = "chat-message-m4-block-0-summary";
    let halves = [(410., [false, true]), (490., [false, false])];
    let ways = halves.map(|half| [(half, false), (half, true)]);
    for ((y, halves), lands_again) in ways.into_iter().flatten() {
        let talk = Talk::new();
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            blocks: details(),
            ..row(4, 8, "")
        });
        let (mut cx, view, _) = open_on(talk, |_| {});
        let route = conversations::link::path(&Address::of(a_page()), None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        cx.run_until_parked();
        in_a_window(&mut cx, false);
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        cx.simulate_bounds(REPLIES, (0., 400.), (700., 160.));
        cx.run_until_parked();
        if lands_again {
            let on_a_reply = InThread {
                root: 2,
                reply: Some(4),
            };
            cx.update(&view, |chat, _, cx| chat.toggle_thread(on_a_reply, cx));
            cx.run_until_parked();
            list_rests_at_its_end(&mut cx, REPLIES, 0..usize::MAX);
        }
        assert_eq!(
            lets_go_of_its_end(&mut cx, (summary, by_hand(y)), &[TIMELINE, REPLIES]),
            halves,
            "{y}, landed on again: {lands_again}"
        );
    }
}
