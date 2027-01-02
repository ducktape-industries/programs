//! Two people on one board, or one person on two devices, from the key or the press: what each sends
//! carries only what they changed, and the one refused keeps their words with the reason beside them.
use super::kept::{
    Held, Next, draw, framed, go, handled, next, receipt, refuse, request, says, seat, sent,
};
use super::*;
use sketch::Op;

const OURS: u64 = 1;
const THEIRS: u64 = 2;

pub(super) fn opened(held: &Held) -> (TestAppContext, Entity<Sketches>) {
    let mut cx = handled(held);
    let editor = cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    (cx, editor)
}

pub(super) fn drawn() -> Held {
    let held = Held::default();
    let mut first = commit(THEIRS, "drawn", 1);
    say(&mut first, 1, "Monday");
    held.borrow_mut().packets.push(first);
    held
}

fn say(packet: &mut Packet, version: u64, words: &str) {
    packet.objects[0].object.write(Cell {
        value: Value::Text(words.into()),
        version,
        origin: version,
    });
}

/// The other person's change 2 of object 1, written on the node and heard by the view.
fn they(cx: &mut TestAppContext, held: &Held, value: Value) {
    let mut theirs = commit(THEIRS, "theirs", 2);
    theirs.objects = held.borrow().packets[0].objects.clone();
    theirs.objects[0].object.write(Cell {
        value,
        version: 2,
        origin: 2,
    });
    held.borrow_mut().packets.push(theirs);
    cx.host().stand::<sketch::Sketch>().moved();
    cx.run_until_parked();
}

fn they_too(cx: &mut TestAppContext, held: &Held, words: &str) {
    let mut theirs = commit(THEIRS, "theirs too", 3);
    theirs.objects = held.borrow().packets[1].objects.clone();
    say(&mut theirs, 3, words);
    held.borrow_mut().packets.push(theirs);
    cx.host().stand::<sketch::Sketch>().moved();
    cx.run_until_parked();
}

pub(super) fn key(cx: &mut TestAppContext, key: &str) {
    cx.simulate_focus("paper");
    match key {
        "enter" => cx.simulate_enter("paper"),
        _ => cx.simulate_key_down("paper", key),
    }
    cx.run_until_parked();
}

fn type_on_the_shape(cx: &mut TestAppContext, words: &str) {
    key(cx, "ctrl-a");
    key(cx, "enter");
    cx.simulate_input("label", words);
    cx.run_until_parked();
}

/// The last edit sent lands as change `n`, with `words` in object 1.
fn lands(cx: &mut TestAppContext, held: &Held, n: u64, words: &str) {
    let key = request(sent(cx).last().expect("an edit went"));
    let mut ours = commit(OURS, &key, n);
    ours.objects = held.borrow().packets.last().unwrap().objects.clone();
    say(&mut ours, n, words);
    held.borrow_mut().packets.push(ours);
    cx.host().stand::<sketch::Sketch>().moved();
    cx.run_until_parked();
}

/// A press on the paper beside the field, which ends the typing.
pub(super) fn press_the_paper(cx: &mut TestAppContext) {
    cx.simulate_mouse_down(
        "paper",
        MouseDownEvent {
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        },
    );
    cx.simulate_mouse_up(
        "paper",
        MouseUpEvent {
            button: MouseButton::Left,
            ..Default::default()
        },
    );
    cx.run_until_parked();
}

pub(super) fn actions(cx: &TestAppContext) -> Vec<Vec<Action>> {
    let edits = sent(cx).into_iter().filter_map(|op| match op {
        Op::Edit { edit, .. } => {
            assert!(edit.guards.is_empty(), "{:?}", edit.guards);
            Some(edit.actions)
        }
        _ => None,
    });
    edits.collect()
}

pub(super) fn words(since: u64, text: &str) -> Vec<Action> {
    vec![Action::Set {
        object: 1,
        since,
        values: vec![Value::Text(text.into())],
    }]
}

#[test]
fn a_move_a_color_and_a_name_say_only_what_was_changed() {
    let held = drawn();
    let (mut cx, _) = opened(&held);
    key(&mut cx, "ctrl-a");
    key(&mut cx, "right");
    let to = Point { x: 1, y: 0 };
    assert_eq!(actions(&cx), [vec![Action::Move { object: 1, to }]]);

    let (mut cx, editor) = opened(&held);
    key(&mut cx, "ctrl-a");
    let red = Value::Color(sketch::Color::Red);
    cx.update(&editor, |v, _, cx| v.style(vec![red.clone()], cx));
    cx.run_until_parked();
    let values = vec![red];
    assert_eq!(actions(&cx), [vec![Action::Put { object: 1, values }]]);

    let (mut cx, _) = opened(&held);
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "rename");
    cx.simulate_input("label", "Launch");
    press_the_paper(&mut cx);
    let title = "Launch".to_owned();
    assert_eq!(actions(&cx), [vec![Action::Title { title }]]);
}

#[test]
fn words_someone_else_wrote_in_first_go_over_what_was_read_and_nobody_is_asked() {
    let held = drawn();
    let (mut cx, editor) = opened(&held);
    type_on_the_shape(&mut cx, "Friday");
    they(&mut cx, &held, Value::Text("Tuesday".into()));
    assert_eq!(cx.field_text("label").as_deref(), Some("Friday"));
    press_the_paper(&mut cx);
    assert_eq!(actions(&cx), [words(1, "Friday")], "over what was read");
    lands(&mut cx, &held, 3, "Tuesday Friday");
    cx.update(&editor, |v, _, _| {
        assert!(v.editor.paper.pending.is_empty());
        assert!(v.editor.rejected.is_empty());
        assert_eq!(v.editor.paper.scene.objects[&1].text(), "Tuesday Friday");
    });
}

#[test]
fn the_room_words_get_goes_with_them_but_never_over_a_place_nobody_here_had_read() {
    let moved = Area {
        origin: Point { x: 90, y: 90 },
        width: 160,
        height: 64,
    };
    for (is_moved, is_worded) in [(false, false), (true, false), (false, true), (true, true)] {
        let held = drawn();
        let (mut cx, _) = opened(&held);
        type_on_the_shape(&mut cx, "Friday");
        match (is_moved, is_worded) {
            (false, false) => {}
            (true, false) => they(&mut cx, &held, Value::Area(moved)),
            (false, true) => they(&mut cx, &held, Value::Text("Tuesday".into())),
            (true, true) => {
                they(&mut cx, &held, Value::Area(moved));
                they_too(&mut cx, &held, "Tuesday");
            }
        }
        cx.simulate_bounds("typed-words", (300., 250.), (160., 240.));
        cx.run_until_parked();
        press_the_paper(&mut cx);
        let sent = actions(&cx).pop().expect("the words");
        let [Action::Set { since, values, .. }] = &sent[..] else {
            panic!("{sent:?}");
        };
        let is_roomier = values.iter().any(|value| value.field() == Field::Area);
        let goes = match (is_moved, is_worded) {
            (false, _) => (1, true),
            (true, false) => (2, true),
            (true, true) => (1, false),
        };
        assert_eq!((*since, is_roomier), goes, "{is_moved} {is_worded}");
    }
}

#[test]
fn words_that_grow_a_box_still_being_saved_go_over_the_change_that_made_it() {
    let held = Held::default();
    let (mut cx, _) = opened(&held);
    draw(&mut cx);
    cx.simulate_input("label", "Order comes in");
    cx.simulate_bounds("typed-words", (300., 250.), (160., 240.));
    cx.run_until_parked();
    cx.simulate_key_down("label", "escape");
    cx.run_until_parked();
    let [made] = &sent(&cx)[..] else {
        panic!("{:?}", sent(&cx));
    };
    held.borrow_mut().packets = vec![commit(OURS, &request(made), 1)];
    cx.host().stand::<sketch::Sketch>().moved();
    cx.run_until_parked();
    let went = actions(&cx).pop().expect("the words");
    let [
        Action::Set {
            object,
            since,
            values,
        },
    ] = &went[..]
    else {
        panic!("{went:?}");
    };
    let fields = values.iter().map(Value::field);
    assert_eq!((*object, *since), (1, 1));
    assert!(fields.eq([Field::Text, Field::Area]));
}

/// "Friday" of one's own is still being saved, and the other person's "Tuesday" lands under it unseen.
fn drawn_over_theirs(held: &Held) -> TestAppContext {
    let (mut cx, _) = opened(held);
    type_on_the_shape(&mut cx, "Friday");
    press_the_paper(&mut cx);
    they(&mut cx, held, Value::Text("Tuesday".into()));
    assert_eq!(actions(&cx), [words(1, "Friday")]);
    cx
}

#[test]
fn words_typed_over_ones_own_still_being_saved_never_cover_words_the_paper_did_not_show() {
    for landed_while_typing in [false, true] {
        for someone_wrote in [false, true] {
            let held = drawn();
            let (mut cx, _) = opened(&held);
            type_on_the_shape(&mut cx, "Friday");
            press_the_paper(&mut cx);
            let (landed, seen) = if someone_wrote {
                they(&mut cx, &held, Value::Text("Tuesday".into()));
                ((3, "Tuesday Friday"), 1)
            } else {
                ((2, "Friday"), 2)
            };
            key(&mut cx, "ctrl-a");
            key(&mut cx, "enter");
            assert_eq!(cx.field_text("label").as_deref(), Some("Friday"));
            if landed_while_typing {
                lands(&mut cx, &held, landed.0, landed.1);
            }
            cx.simulate_input("label", "Saturday");
            press_the_paper(&mut cx);
            if !landed_while_typing {
                lands(&mut cx, &held, landed.0, landed.1);
            }
            let sent = [words(1, "Friday"), words(seen, "Saturday")];
            assert_eq!(actions(&cx), sent, "{landed:?} {landed_while_typing}");
        }
    }
}

#[test]
fn a_deletion_pressed_over_ones_own_words_still_being_saved_says_what_it_did_not_see() {
    let held = drawn();
    let mut cx = drawn_over_theirs(&held);
    key(&mut cx, "ctrl-a");
    key(&mut cx, "delete");
    refuse(
        &mut cx,
        "request_closed",
        say!(this_change_didnt_reach_network),
    );
    let Some(Op::Edit { edit, .. }) = sent(&cx).pop() else {
        panic!("{:?}", sent(&cx));
    };
    let delete = Action::Delete {
        object: 1,
        since: 2,
    };
    assert_eq!(edit.actions, [delete]);
    let words = sketch::Guard {
        object: 1,
        fields: vec![Field::Text],
        since: 1,
    };
    assert_eq!(edit.guards, [words]);
}

#[test]
fn words_typed_over_ones_own_that_stood_already_were_seen_where_those_stand() {
    let edit = |actions| Batch {
        actions,
        guards: vec![],
    };
    let mut p = Paper::default();
    p.scene.apply(commit(THEIRS, "drawn", 1).objects);
    p.stage("friday".into(), edit(words(1, "Friday")), 1);
    assert_eq!(p.ready(7, Default::default()).len(), 1);
    let mut theirs = commit(THEIRS, "theirs", 2);
    theirs.objects = commit(THEIRS, "drawn", 1).objects;
    say(&mut theirs, 2, "Friday");
    p.install(1, 1, vec![theirs]);
    let seen = p.seen(1, Field::Text, 2);
    assert_eq!(seen, 1);
    p.stage("saturday".into(), edit(words(seen, "Saturday")), 2);
    p.draft("friday").unwrap().status = Status::Stood;
    assert_eq!(p.read_again().len(), 1);
    let sends = p.ready(7, Default::default());
    let [(_, pending::Step::Send(Op::Edit { edit, .. }))] = &sends[..] else {
        panic!("{sends:?}");
    };
    assert_eq!(edit.actions, words(2, "Saturday"));
}

#[test]
fn words_brought_back_still_go_over_what_they_were_typed_over_after_the_view_went_away() {
    for by in [Next::Redeployed, Next::Launched] {
        let held = drawn();
        let mut cx = drawn_over_theirs(&held);
        refuse(
            &mut cx,
            "request_closed",
            say!(this_change_didnt_reach_network),
        );
        assert!(
            says(&cx, say!(this_change_didnt_reach_network)),
            "{:?}",
            cx.texts()
        );
        assert!(says(&cx, "Friday"), "{:?}", cx.texts());
        cx.simulate_click("reedit");
        cx.run_until_parked();
        let (mut cx, _) = next(cx, &held, by);
        assert_eq!(cx.field_text("label").as_deref(), Some("Friday"));
        they_too(&mut cx, &held, "Wednesday");
        press_the_paper(&mut cx);
        assert_eq!(actions(&cx).pop(), Some(words(1, "Friday")), "{by:?}");
    }
}

#[test]
fn words_for_a_shape_deleted_meanwhile_keep_their_field_and_open_as_a_text_of_their_own() {
    let held = drawn();
    let (mut cx, _) = opened(&held);
    type_on_the_shape(&mut cx, "Friday");
    they(&mut cx, &held, Value::Life(false));
    assert_eq!(cx.field_text("label").as_deref(), Some("Friday"));
    press_the_paper(&mut cx);
    let why = "Grace deleted object 1 at change 2";
    refuse(&mut cx, "stale", why);
    assert!(says(&cx, why), "{:?}", cx.texts());
    assert!(says(&cx, "Friday"), "{:?}", cx.texts());
    cx.host().never::<Submit<sketch::Sketch>>();
    cx.simulate_click("reedit");
    cx.run_until_parked();
    assert_eq!(cx.field_text("label").as_deref(), Some("Friday"));
    press_the_paper(&mut cx);
    let last = actions(&cx).pop().expect("the words went");
    let [Action::Add { kind, values, .. }] = &last[..] else {
        panic!("{last:?}");
    };
    assert_eq!(*kind, Kind::Text);
    assert!(values.contains(&Value::Text("Friday".into())));
}

#[test]
fn a_field_opened_and_left_puts_nothing_back_over_what_someone_wrote_meanwhile() {
    let held = drawn();
    let (mut cx, _) = opened(&held);
    key(&mut cx, "ctrl-a");
    key(&mut cx, "enter");
    they(&mut cx, &held, Value::Text("Tuesday".into()));
    press_the_paper(&mut cx);
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));

    let held = drawn();
    let (mut cx, _) = opened(&held);
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "rename");
    held.borrow_mut().title = Some("Launch".into());
    they(&mut cx, &held, Value::Color(sketch::Color::Red));
    press_the_paper(&mut cx);
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
    assert_eq!(names_shown(&cx).pop().as_deref(), Some("Launch"));
}

#[test]
fn a_deletion_someone_made_first_ends_with_no_word_and_its_undo_with_it() {
    let held = drawn();
    let (mut cx, editor) = opened(&held);
    key(&mut cx, "ctrl-a");
    key(&mut cx, "delete");
    cx.simulate_click("Undo (Ctrl Z)");
    cx.run_until_parked();
    let mut theirs = commit(THEIRS, "theirs", 2);
    theirs.objects = held.borrow().packets[0].objects.clone();
    theirs.objects[0].object.write(Cell {
        value: Value::Life(false),
        version: 2,
        origin: 2,
    });
    held.borrow_mut().packets.push(theirs);
    cx.host()
        .handle::<Submit<sketch::Sketch>>(|_| Ok(view::testing::applied(abi::encode(&receipt(0)))));
    cx.host().answer_held::<Submit<sketch::Sketch>>();
    cx.run_until_parked();
    cx.update(&editor, |v, _, _| {
        assert!(v.editor.paper.pending.is_empty());
        assert!(v.editor.rejected.is_empty());
        assert!(v.editor.paper.scene.objects.is_empty());
        assert_eq!(v.editor.number(), 2);
    });
    assert_eq!(sent(&cx).len(), 1, "nothing of theirs is taken back");
}

#[test]
fn a_color_chosen_while_words_were_refused_still_goes_out() {
    let mut p = Paper::default();
    p.scene.apply(commit(THEIRS, "drawn", 1).objects);
    let edit = |action| Batch {
        actions: vec![action],
        guards: vec![],
    };
    let red = || vec![Value::Color(sketch::Color::Red)];
    p.stage("words".into(), edit(words(0, "Friday").remove(0)), 1);
    let color = Action::Put {
        object: 1,
        values: red(),
    };
    p.stage("color".into(), edit(color.clone()), 1);
    assert_eq!(p.ready(7, Default::default()).len(), 1);
    assert_eq!(p.reject("words").len(), 1);
    let sends = p.ready(7, Default::default());
    let [(_, pending::Step::Send(Op::Edit { edit, .. }))] = &sends[..] else {
        panic!("{sends:?}");
    };
    assert_eq!(edit.actions, [color]);
}

#[test]
fn refusals_with_no_words_in_them_are_said_once_and_never_over_words() {
    let held = drawn();
    let (mut cx, editor) = opened(&held);
    type_on_the_shape(&mut cx, "Friday");
    press_the_paper(&mut cx);
    refuse(
        &mut cx,
        "request_closed",
        say!(this_change_didnt_reach_network),
    );
    for _ in 0..3 {
        cx.host().never::<Submit<sketch::Sketch>>();
        key(&mut cx, "ctrl-a");
        key(&mut cx, "right");
        refuse(&mut cx, "stale", "Grace deleted object 1 at change 2");
    }
    cx.update(&editor, |v, _, _| assert_eq!(v.editor.rejected.len(), 2));
    cx.simulate_click("discard");
    cx.run_until_parked();
    assert!(says(&cx, "Friday"), "{:?}", cx.texts());
}
