//! What floats over the paper is pressed as a hand presses it, with the paper under the pointer too:
//! the press is the control's alone. And what was left behind stands as it is by then.
use super::by_keys::{boards, on_the_boards_of};
use super::kept::{Held, go, on_board};
use super::large::{at_the_start_of, beside, boxes, moves_to, presses_at};
use super::two_writers::{actions, drawn, key, opened, press_the_paper, words};
use super::*;
use view::testing::laid::laid_within;

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_press_over("paper", name);
    cx.run_until_parked();
}

fn named(title: &str) -> Held {
    let held = Held::default();
    held.borrow_mut().title = Some(title.into());
    held
}

#[test]
fn the_name_typed_on_a_phone_has_the_top_of_the_paper_to_itself() {
    let mut cx = on_board(&named("Delivery"));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.find("control-link").is_some());
    cx.simulate_click("title");
    cx.run_until_parked();
    assert_eq!(cx.field_text("label").as_deref(), Some("Delivery"));
    assert!(cx.find("control-link").is_none(), "it lay over the field");
    cx.simulate_submit("label");
    cx.run_until_parked();
    assert!(cx.find("control-link").is_some());
}

#[test]
fn a_panel_on_a_phone_stands_on_the_tools_and_never_over_them() {
    let (mut cx, _) = open(false, true);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_click("ask");
    cx.run_until_parked();
    let (whole, over_a_keyboard) = (730., 360.);
    for height in [whole, over_a_keyboard] {
        let laid = laid_within(cx.node("sketch"), cx.styles(), (390., height));
        let place = |key: &str| laid.place(key).unwrap_or_else(|| panic!("{key} stands"));
        let (panel, actions) = (place("properties"), place("sketch-actions"));
        let between = actions.top - panel.bottom;
        assert!((0. ..16.).contains(&between), "{panel:?} over {actions:?}");
        assert!(panel.top >= 0., "{panel:?}");
        assert!(place("sketch-tools").bottom <= height);
    }
}

#[test]
fn a_board_is_renamed_from_the_name_it_shows() {
    for (title, shown) in [("Delivery", "Delivery"), ("", "Sketch 7")] {
        let (mut cx, editor) = opened(&named(title));
        press(&mut cx, "title");
        assert_eq!(cx.field_text("label").as_deref(), Some(shown));
        let chosen = cx.update(&editor, |v, _, _| {
            let typing = v.editor.panel.typing().expect("the name is typed");
            typing.words.selection()
        });
        assert_eq!(chosen, 0..shown.len(), "what is typed takes its place");
        press(&mut cx, "label");
        cx.simulate_input("label", "Launch");
        cx.simulate_submit("label");
        cx.run_until_parked();
        let title = "Launch".to_owned();
        assert_eq!(actions(&cx), [vec![Action::Title { title }]]);
        cx.update(&editor, |v, _, _| assert!(v.editor.panel.is_none()));
    }
}

#[test]
fn escape_and_a_name_left_as_it_was_change_nothing() {
    let (mut cx, _) = opened(&named(""));
    press(&mut cx, "title");
    cx.simulate_input("label", "Launch");
    cx.simulate_key_down("label", "escape");
    cx.run_until_parked();
    assert!(cx.has_text("Sketch 7"), "{:?}", cx.texts());
    press(&mut cx, "title");
    cx.simulate_submit("label");
    cx.run_until_parked();
    assert!(actions(&cx).is_empty(), "{:?}", actions(&cx));
}

#[test]
fn what_more_holds_is_pressed_while_the_paper_behind_it_hears_nothing() {
    let (mut cx, editor) = opened(&Held::default());
    let mut presses = |name: &str| {
        press(&mut cx, name);
        let begun = cx.update(&editor, |v, _, _| v.editor.hand.gesture.is_some());
        assert!(!begun, "{name} chose a part of the paper");
        cx.texts()
    };
    let says = |texts: Vec<String>, words: &str| assert!(texts.iter().any(|t| t == words));
    says(presses("control-ellipsis"), "Changes");
    says(presses("history"), "No changes yet");
    presses("dismiss");
    presses("control-ellipsis");
    presses("lock");
    presses("multi");
    says(presses("control-ellipsis"), "Changes");
}

#[test]
fn a_switch_in_more_keeps_its_name_and_a_check_says_that_it_is_on() {
    let (mut cx, editor) = opened(&Held::default());
    press(&mut cx, "control-ellipsis");
    let mut turned = |id: &str, name: &str, is_on: fn(&Editor) -> bool| {
        let stands = |cx: &mut TestAppContext| {
            let row = cx.node(id);
            let drawn = format!("{row:?}");
            assert!(drawn.contains(name), "{drawn}");
            let is_checked = drawn.contains("icons/check.svg");
            let is_said_on = cx.interactivity(id).aria.toggled == Some(view::Toggled::True);
            assert_eq!(is_checked, is_said_on, "{name}");
            assert_eq!(cx.update(&editor, |v, _, _| is_on(&v.editor)), is_checked);
            is_checked
        };
        let before = stands(&mut cx);
        press(&mut cx, id);
        if !cx.has_text("Changes") {
            press(&mut cx, "control-ellipsis");
        }
        assert_ne!(stands(&mut cx), before, "{name}");
    };
    turned("lock", "Release tool after drawing (Q)", |e| !e.hand.locked);
    turned("lock", "Release tool after drawing (Q)", |e| !e.hand.locked);
    turned("multi", "Select multiple", |e| e.hand.multi);
    turned("multi", "Select multiple", |e| e.hand.multi);
}

#[test]
fn a_style_is_put_on_what_is_chosen_and_a_label_pressed_goes_on_being_typed() {
    let (mut cx, _) = opened(&drawn());
    key(&mut cx, "ctrl-a");
    press(&mut cx, "color-Red");
    let values = vec![Value::Color(sketch::Color::Red)];
    assert_eq!(actions(&cx), [vec![Action::Put { object: 1, values }]]);

    let (mut cx, _) = opened(&drawn());
    key(&mut cx, "ctrl-a");
    key(&mut cx, "enter");
    press(&mut cx, "label");
    cx.simulate_input("label", "Tuesday");
    press_the_paper(&mut cx);
    assert_eq!(actions(&cx), [words(1, "Tuesday")]);
}

#[test]
fn a_drag_goes_on_under_the_controls_and_the_paper_forgets_a_pointer_that_left_it() {
    let (mut cx, editor) = beside(boxes(1));
    go(&mut cx, "7");
    let edge = at_the_start_of(&mut cx, &editor, 1);
    moves_to(&mut cx, edge);
    let outlined = |cx: &mut TestAppContext| cx.update(&editor, |v, _, _| v.editor.hand.hover);
    assert_eq!(outlined(&mut cx), Some(1));
    cx.simulate_hover("paper", false);
    assert_eq!(outlined(&mut cx), None);

    let keeps = |cx: &TestAppContext| cx.interactivity("sketch-tools").block_mouse_except_scroll;
    assert!(keeps(&cx));
    presses_at(&mut cx, edge);
    assert!(!keeps(&cx), "the paper would lose the drag there");
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: edge,
        ..Default::default()
    };
    cx.simulate_mouse_up("paper", up);
    assert!(keeps(&cx));
}

#[test]
fn my_boards_are_shown_at_once_as_they_are_when_a_board_is_left() {
    let held = Held::default();
    held.borrow_mut().boards = boards([8, 9]);
    let mut cx = on_the_boards_of(&held);
    cx.simulate_click("board-9");
    cx.run_until_parked();
    held.borrow_mut().boards = boards([10, 8]);
    cx.host().stand::<sketch::Sketch>().moved();
    cx.run_until_parked();
    cx.host().never::<Asked<sketch::Sketch>>();
    press(&mut cx, "My boards");
    assert!(cx.has_text("Board 10"), "{:?}", cx.texts());
    assert!(!cx.has_text("Board 9"), "{:?}", cx.texts());
}
