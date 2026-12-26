//! A press by hand on a message leaves nothing behind: no lit row and no actions standing over it. The
//! keys and a screen reader choose a message, whose actions then stay, and Shift takes several.
use super::linear::reply;
use super::threads::a_whole_page;
use super::*;

const LIST: &str = "chat-message-list";

fn presses(cx: &mut TestAppContext, message: &str, shift: bool) {
    let cell = format!("chat-message-{message}");
    let modifiers = view::Modifiers {
        shift,
        ..Default::default()
    };
    goes_down(cx, &cell, modifiers);
    cx.simulate_click_with(&cell, modifiers);
    cx.run_until_parked();
}

fn goes_down(cx: &mut TestAppContext, on: &str, modifiers: view::Modifiers) {
    let event = view::MouseDownEvent {
        modifiers,
        click_count: 1,
        ..Default::default()
    };
    cx.simulate_mouse_down(on, event);
    cx.run_until_parked();
}

fn ground(cx: &TestAppContext, message: &str) -> String {
    let card = cx.style(&format!("chat-message-{message}-card"));
    format!("{:?}", card.background)
}

fn actions_stand(cx: &TestAppContext, message: &str) -> bool {
    let only_drawn_where_they_stand = format!("chat-message-{message}-more-cell");
    cx.find(&only_drawn_where_they_stand).is_some()
}

fn taken(view: &Entity<Conversation>) -> usize {
    view.read(|chat| chat.copy_count())
}

#[test]
fn a_press_by_hand_on_a_message_leaves_nothing_lit_and_no_actions_standing() {
    let talk = Talk::new();
    (talk.replies.borrow_mut()).push(reply(4, 2, 8, "the one reply"));
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    for message in ["m1", "m4"] {
        let at_rest = ground(&cx, message);
        cx.simulate_hover(&format!("chat-message-{message}-row"), true);
        presses(&mut cx, message, false);
        assert_eq!(ground(&cx, message), at_rest, "{message}");
        assert!(!actions_stand(&cx, message), "{message}");
        assert_eq!(taken(&view), 0, "{message}");
    }
}

/// So the app builds the buttons as the pointer shows them, and not with every row.
#[test]
fn the_actions_only_the_pointer_shows_say_their_own_size() {
    let (cx, _, _) = opened();
    for message in ["m1", "m2", "m3"] {
        let strip = cx.style(&format!("chat-message-{message}-actions"));
        let shows = format!("{:?} {:?}", strip.visibility, strip.position);
        assert_eq!(shows, "Some(Hidden) Some(Absolute)", "{message}");
        let size = &strip.size;
        assert!(size.width.is_some() && size.height.is_some(), "{message}");
    }
}

#[test]
fn shift_takes_from_the_message_pressed_last_until_a_press_elsewhere() {
    let (mut cx, view, _) = opened();
    presses(&mut cx, "m1", false);
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 3);
    presses(&mut cx, "m2", false);
    assert_eq!(taken(&view), 0, "a press without Shift lets them go");
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 2, "from the one pressed last");
    presses(&mut cx, "m1", false);
    goes_down(&mut cx, "chat-panes", Default::default());
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 1, "nothing showed where it would start");
}

#[test]
fn enter_or_a_readers_press_chooses_a_message_until_the_next_or_a_press_by_hand() {
    let (mut cx, view, _) = opened();
    let at_rest = ground(&cx, "m3");
    let enter = |cx: &mut TestAppContext| {
        cx.simulate_focus(LIST);
        cx.simulate_key_down(LIST, "enter");
        cx.run_until_parked();
    };
    let reader = |cx: &mut TestAppContext| {
        cx.simulate_enter("chat-message-m3");
        cx.run_until_parked();
    };
    let ways: [&dyn Fn(&mut TestAppContext); 2] = [&enter, &reader];
    for chooses in ways {
        chooses(&mut cx);
        assert_ne!(ground(&cx, "m3"), at_rest);
        assert!(actions_stand(&cx, "m3"));
        chooses(&mut cx);
        assert_eq!(ground(&cx, "m3"), at_rest);
        assert!(!actions_stand(&cx, "m3"));
        chooses(&mut cx);
        cx.simulate_hover("chat-message-m3-row", true);
        presses(&mut cx, "m3", false);
        assert_eq!(ground(&cx, "m3"), at_rest);
        assert!(!actions_stand(&cx, "m3"));
        cx.simulate_hover("chat-message-m3-row", false);
        chooses(&mut cx);
        presses(&mut cx, "m1", true);
        assert_eq!(taken(&view), 3, "Shift takes from the one chosen");
        goes_down(&mut cx, "chat-panes", Default::default());
    }
}
