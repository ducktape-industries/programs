//! Each part of a board says its own failure and asks for its own answer again, the camera shows what
//! it was asked to once the paper has a size, and nothing is sent that would change nothing.
use super::kept::{Held, draw, framed, go, handled, on_board, request, says, seat, sent};
use super::*;
use std::{cell::Cell as Flag, rc::Rc};

const GONE: &str = "the node is gone";
const NO_BYTES: &str = "no random bytes";

/// Answers as `held` does and, until the flag is cleared, refuses what `refuses` picks.
fn breaks(cx: &TestAppContext, held: &Held, refuses: fn(&Read) -> bool) -> Rc<Flag<bool>> {
    let (node, broken) = (held.clone(), Rc::new(Flag::new(true)));
    let is_broken = broken.clone();
    cx.host().handle::<Asked<sketch::Sketch>>(move |query| {
        if is_broken.get() && refuses(&query) {
            return Err(Error::new("unavailable", GONE));
        }
        Ok(node.borrow().answer(query))
    });
    broken
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn gives_bytes(cx: &TestAppContext) {
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![1; len as usize]));
}

#[test]
fn a_history_that_could_not_be_read_says_so_in_its_panel_and_is_read_again_there() {
    let held = Held::default();
    held.borrow_mut().packets.push(commit(2, "drawn", 1));
    let mut cx = on_board(&held);
    let broken = breaks(&cx, &held, |query| {
        matches!(query, Read::Changes { newest: true, .. })
    });
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "history");
    assert!(says(&cx, GONE), "{:?}", cx.texts());
    broken.set(false);
    press(&mut cx, "retry-changes");
    assert!(says(&cx, "#1 · Ada · Edited 1 object"), "{:?}", cx.texts());
    assert!(!says(&cx, GONE));
}

#[test]
fn a_history_says_how_many_changes_it_holds_only_once_its_oldest_is_read() {
    let held = Held::default();
    held.borrow_mut().packets = vec![commit(2, "drawn", 1), commit(2, "moved", 2)];
    let mut cx = on_board(&held);
    let node = held.clone();
    cx.host().handle::<Asked<sketch::Sketch>>(move |query| {
        let turned = match &query {
            Read::Changes { newest, page, .. } if *newest => Some(page.after.is_some()),
            _ => None,
        };
        let mut answered = node.borrow().answer(query);
        if let (Reply::Changes(page), Some(is_older)) = (&mut answered, turned) {
            page.items = vec![page.items.remove(usize::from(is_older))];
            page.next = (!is_older).then(|| vec![1]);
        }
        Ok(answered)
    });
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "history");
    let told = |cx: &TestAppContext| cx.interactivity("changes").aria.row_count;
    assert!(says(&cx, "#2 · Ada · Edited 1 object"), "{:?}", cx.texts());
    assert_eq!(told(&cx), None);
    press(&mut cx, "more-changes");
    assert!(says(&cx, "#1 · Ada · Edited 1 object"), "{:?}", cx.texts());
    assert_eq!(told(&cx), Some(2));
}

#[test]
fn a_change_is_said_whole_in_its_row() {
    let held = Held::default();
    held.borrow_mut().packets.push(commit(2, "drawn", 1));
    let mut cx = on_board(&held);
    picks_from_a_menu(&mut cx, OF_THE_BOARD, "history");
    let mut within = vec![cx.node("change-1")];
    while let Some(node) = within.pop() {
        let style = node.style().map(|style| &cx.styles()[style]);
        let is_cut = style.is_some_and(|style| style.text.text_overflow.is_some());
        assert!(!is_cut, "what was done stands last in its words");
        within.extend(node.children());
    }
}

#[test]
fn random_bytes_refused_before_a_board_opened_are_asked_for_again_on_it() {
    let held = Held::default();
    let mut cx = handled(&held);
    cx.host().refuse::<HostRandom>("unavailable", NO_BYTES);
    cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    assert!(says(&cx, NO_BYTES), "{:?}", cx.texts());
    gives_bytes(&cx);
    press(&mut cx, "retry");
    assert!(!says(&cx, NO_BYTES), "{:?}", cx.texts());
    draw(&mut cx);
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn the_list_and_the_random_bytes_both_refused_are_each_asked_for_again() {
    let held = Held::default();
    let mut cx = handled(&held);
    cx.host().refuse::<HostRandom>("unavailable", NO_BYTES);
    let broken = breaks(&cx, &held, |query| matches!(query, Read::Mine { .. }));
    cx.open::<Sketches>();
    go(&mut cx, "");
    seat(&mut cx, 1);
    assert!(says(&cx, GONE), "{:?}", cx.texts());
    assert!(says(&cx, NO_BYTES), "{:?}", cx.texts());
    broken.set(false);
    press(&mut cx, "retry");
    assert!(!says(&cx, GONE), "{:?}", cx.texts());
    assert!(says(&cx, NO_BYTES), "{:?}", cx.texts());
    gives_bytes(&cx);
    press(&mut cx, "retry-seed");
    assert!(!says(&cx, NO_BYTES), "{:?}", cx.texts());
    press(&mut cx, "create");
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn a_change_that_could_not_be_read_is_read_again_and_ends_the_draft_it_carries() {
    let held = Held::default();
    let mut old = on_board(&held);
    draw(&mut old);
    let drawn = request(&sent(&old)[0]);
    held.borrow_mut().packets.push(commit(1, &drawn, 1));
    let saved = old.snapshot().expect("the view is saved");
    let mut cx = handled(&held);
    let broken = breaks(&cx, &held, |query| matches!(query, Read::Changes { .. }));
    cx.host().share_store(&old.host());
    old.close();
    cx.host().handle::<Submit<sketch::Sketch>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 1,
            refusal: Error::new("already_exists", "read the receipt of this request"),
        })
    });
    let editor = cx.restore::<Sketches>(&saved).expect("the view is back");
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    assert!(says(&cx, GONE), "{:?}", cx.texts());
    cx.update(&editor, |v, _, _| {
        assert_eq!(v.editor.paper.pending.len(), 1);
    });
    broken.set(false);
    press(&mut cx, "retry");
    assert!(!says(&cx, GONE), "{:?}", cx.texts());
    cx.update(&editor, |v, _, _| {
        assert!(v.editor.paper.pending.is_empty());
    });
    assert_eq!(sent(&cx).len(), 1);
}

#[test]
fn a_refused_head_leaves_a_read_on_its_way_to_say_how_it_ends() {
    let refusal = || Error::new("unavailable", GONE);
    let (mut cx, editor) = open(false, true);
    cx.update(&editor, |_, _, cx| {
        let mut board = BoardRead::Reading {
            again: true,
            _read: cx.spawn(async |_, _| {}),
        };
        board.refused(refusal());
        assert!(matches!(board, BoardRead::Reading { again: true, .. }));
    });
    let mut board = BoardRead::Rests;
    board.refused(refusal());
    assert_eq!(board.failed(), Some(GONE));
}

#[test]
fn the_keys_the_zoom_buttons_name_zoom_the_paper() {
    let held = Held::default();
    let mut cx = on_board(&held);
    cx.simulate_bounds("paper-bounds", (0., 0.), (800., 600.));
    cx.run_until_parked();
    cx.simulate_focus("paper");
    cx.simulate_shortcut(crate::shortcuts::ZOOM_IN, &["i"]);
    cx.simulate_shortcut(crate::shortcuts::ZOOM_OUT, &["ctrl-u"]);
    for (key, scale) in [
        ("i", "200%"),
        ("ctrl-u", "100%"),
        ("ctrl-u", "50%"),
        ("!", "100%"),
    ] {
        cx.simulate_key_down("paper", key);
        cx.run_until_parked();
        assert!(cx.has_text(scale), "{key}: {:?}", cx.texts());
    }
}

#[test]
fn what_is_to_be_seen_waits_for_the_papers_size_and_then_leaves_the_camera_alone() {
    let mut scene = scene::Scene::default();
    scene.apply(drawing());
    let mut lens = Lens::default();
    let paper = view::Bounds {
        origin: view::Point {
            x: px(10.),
            y: px(20.),
        },
        size: Size {
            width: px(300.),
            height: px(200.),
        },
    };
    lens.fit(None, &scene);
    assert!(lens.placed(Sheet::of(&paper), &scene));
    let fitted = lens.camera.scale;
    assert!(fitted < 1.);
    lens.zoom(2.);
    assert!(!lens.placed(Sheet::of(&paper), &scene));
    assert_eq!(lens.camera.scale, fitted * 2.);
}

const PHONE: [f32; 2] = [390., 700.];

#[test]
fn what_is_made_out_of_sight_is_brought_into_it_at_the_scale_the_paper_has() {
    let (_, mut lens) = nothing_on(PHONE);
    for (x, y) in [(900, 40), (-900, 40), (40, 2_000)] {
        let made = Area {
            origin: Point { x, y },
            width: 200,
            height: 120,
        };
        let scale = lens.camera.scale;
        lens.brings(made);
        assert!(lens.shows(made), "{made:?}");
        let camera = lens.camera;
        assert_eq!(camera.scale, scale);
        lens.brings(made);
        assert_eq!(lens.camera, camera, "what is in sight stays where it is");
    }
}

fn boxed(id: u64, x: i32, y: i32) -> Snapshot {
    painted(id, Kind::Rectangle, vec![at(x, y, 200, 120)], vec![])
}

fn nothing_on(size: [f32; 2]) -> (scene::Scene, Lens) {
    nothing_under(size, 0.)
}

fn nothing_under(size: [f32; 2], controls: f32) -> (scene::Scene, Lens) {
    let scene = scene::Scene::default();
    let mut lens = Lens::default();
    let paper = view::Bounds {
        origin: view::Point::default(),
        size: Size {
            width: px(size[0]),
            height: px(size[1]),
        },
    };
    lens.placed(Sheet::of(&paper).under(px(controls)), &scene);
    (scene, lens)
}

fn opened(objects: Vec<Snapshot>, size: [f32; 2]) -> (scene::Scene, Lens) {
    let (mut scene, mut lens) = nothing_on(size);
    scene.apply(objects);
    lens.open(&scene, true);
    (scene, lens)
}

#[test]
fn a_board_read_in_parts_is_placed_once_and_what_lands_after_moves_nothing() {
    let (mut scene, mut lens) = nothing_on(PHONE);
    scene.apply(vec![boxed(1, 0, 40)]);
    lens.open(&scene, false);
    assert!(!lens.is_set(), "the rest could move what is shown whole");
    scene.apply((1..12).map(|n| boxed(n + 1, n as i32 * 320, 40)));
    lens.open(&scene, false);
    assert!(lens.is_set() && lens.shows(scene.area(1).unwrap()));
    lens.camera.pan[0] -= 500.;
    let moved = lens.camera;
    scene.apply(vec![boxed(20, -3_000, 0)]);
    lens.open(&scene, true);
    assert_eq!(lens.camera, moved, "a hand moved it meanwhile");

    let (mut scene, mut lens) = nothing_on(PHONE);
    scene.apply(vec![boxed(1, 0, 0)]);
    lens.open(&scene, false);
    scene.apply(vec![boxed(2, 0, 400)]);
    lens.open(&scene, true);
    assert!(lens.is_set() && lens.shows(scene.whole().unwrap()));
}

#[test]
fn a_wide_board_read_in_parts_opens_under_the_controls_with_no_gap_over_what_landed_first() {
    let row = |at: i32| (0..60).map(move |n| boxed((at * 60 + n + 1) as u64, n * 320, at * 260));
    for (size, controls) in [(PHONE, 0.), ([1100., 760.], 80.)] {
        let (mut scene, mut lens) = nothing_under(size, controls);
        scene.apply(row(0).chain(row(1)));
        lens.open(&scene, false);
        assert!(lens.is_set(), "wider than the paper");
        let opened = lens.camera;
        let [_, top] = opened.screen(Point { x: 0, y: 0 });
        let gap = top - controls;
        assert!((0. ..size[1] / 10.).contains(&gap), "{gap}");
        scene.apply((2..8).flat_map(row));
        lens.open(&scene, true);
        assert_eq!(lens.camera, opened, "what lands after moves nothing");
    }
}

#[test]
fn a_board_whose_words_a_phone_cannot_show_whole_opens_where_it_begins() {
    let row: Vec<_> = (0..12).map(|n| boxed(n + 1, n as i32 * 320, 40)).collect();
    let (scene, mut lens) = opened(row, PHONE);
    let words = design::ink::TEXT[0] as f32 * lens.camera.scale;
    assert!(words >= 10., "{words}");
    assert!(lens.shows(scene.area(1).unwrap()), "it begins in sight");
    let [_, middle] = lens.camera.screen(Point { x: 0, y: 100 });
    assert!((middle - PHONE[1] / 2.).abs() < 1., "{middle}");
    lens.fit(None, &scene);
    assert!(lens.shows(scene.whole().unwrap()), "zoomed to fit");

    let apart = vec![
        boxed(1, 0, 4_000),
        boxed(2, 3_000, 0),
        boxed(3, 5_000, 5_000),
    ];
    let (scene, lens) = opened(apart, PHONE);
    assert!(lens.shows(scene.area(2).unwrap()), "no empty paper");

    let (scene, lens) = opened(drawing(), [1100., 760.]);
    assert!(lens.shows(scene.whole().unwrap()), "what reads whole is");
}

#[test]
fn a_drawing_moved_out_of_sight_on_a_phone_is_found_again_from_more() {
    let (mut cx, editor) = open(false, true);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    let paper = view::Bounds {
        origin: view::Point::default(),
        size: Size {
            width: px(390.),
            height: px(700.),
        },
    };
    let whole = cx.update(&editor, |v, _, cx| {
        let e = &mut v.editor;
        e.paper.stage("one".into(), rect(), 0);
        let whole = e.paper.scene.whole().expect("a rectangle was drawn");
        e.lens.placed(Sheet::of(&paper), &e.paper.scene);
        e.lens.camera.pan = [5000., 5000.];
        assert!(!e.lens.shows(whole), "it was moved away");
        e.panel = Panel::More(ui::Menu::of(ui::Whose::Board));
        cx.notify();
        whole
    });
    cx.run_until_parked();
    press(&mut cx, "Zoom to fit");
    cx.update(&editor, |v, _, _| {
        assert!(v.editor.lens.shows(whole), "the whole drawing is in sight");
        assert!(matches!(v.editor.panel, Panel::None));
    });
}

#[test]
fn shapes_already_in_line_are_aligned_by_sending_nothing() {
    let held = Held::default();
    let packets = [commit(1, "one", 1), commit(1, "two", 2)];
    held.borrow_mut().packets.extend(packets);
    let mut cx = on_board(&held);
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "ctrl-a");
    cx.run_until_parked();
    picks_from_a_menu(&mut cx, OF_WHAT_IS_CHOSEN, "left");
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));
}

#[test]
fn an_end_let_go_where_it_was_bound_asks_for_nothing() {
    let mut scene = scene::Scene::default();
    scene.apply(drawing());
    let held = scene.end_at(Point { x: 599, y: 60 }, Point { x: 599, y: 60 });
    assert_eq!(held.bound(), Some(2));
    let arrow = vec![Value::Start(side(1, sketch::Side::Right)), Value::End(held)];
    scene.apply(vec![painted(9, Kind::Arrow, arrow, vec![])]);
    let gesture = Gesture {
        drag: Drag::Reconnect(9, Field::End),
        since: 0,
        start: Point { x: 599, y: 60 },
        at: Point { x: 590, y: 62 },
    };
    let batch = gesture.release(&scene, &[], Editor::default().default_size());
    assert!(batch.actions.is_empty());
}

#[test]
fn a_paper_measured_before_the_account_is_known_is_the_next_boards_too() {
    let held = Held::default();
    let mut cx = handled(&held);
    let editor = cx.open::<Sketches>();
    go(&mut cx, "7");
    cx.simulate_bounds("paper-bounds", (0., 0.), (800., 600.));
    go(&mut cx, "8");
    seat(&mut cx, 1);
    cx.update(&editor, |v, _, _| {
        assert_eq!(v.editor.lens.sheet.size, [800., 600.]);
    });
}

#[test]
fn a_board_returned_to_is_drawn_on_the_paper_as_it_lies_by_then() {
    let held = Held::default();
    let mut cx = handled(&held);
    let editor = cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    cx.simulate_bounds("paper-bounds", (0., 0.), (800., 600.));
    draw(&mut cx);
    go(&mut cx, "8");
    cx.simulate_bounds("paper-bounds", (0., 0.), (400., 300.));
    cx.run_until_parked();
    go(&mut cx, "7");
    cx.update(&editor, |v, _, _| {
        assert_eq!(v.editor.paper.pending.len(), 1);
        assert_eq!(v.editor.lens.sheet.size, [400., 300.]);
    });
}

#[test]
fn a_head_answered_after_a_refusal_takes_the_refusal_off_the_board() {
    let held = Held::default();
    let mut cx = on_board(&held);
    let boards = cx.host().stand::<sketch::Sketch>();
    let broken = breaks(&cx, &held, |query| matches!(query, Read::Board { .. }));
    boards.moved();
    cx.run_until_parked();
    assert!(says(&cx, GONE), "{:?}", cx.texts());
    broken.set(false);
    boards.moved();
    cx.run_until_parked();
    assert!(!says(&cx, GONE), "{:?}", cx.texts());
}

#[test]
fn a_change_found_while_a_label_is_typed_leaves_the_words() {
    let held = Held::default();
    held.borrow_mut().packets.push(commit(2, "drawn", 1));
    let mut cx = on_board(&held);
    cx.host().never::<Asked<sketch::Sketch>>();
    go(&mut cx, "7/change/1");
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "ctrl-a");
    cx.simulate_enter("paper");
    cx.run_until_parked();
    cx.simulate_input("label", "Packing");
    let node = held.clone();
    cx.host()
        .handle::<Asked<sketch::Sketch>>(move |query| Ok(node.borrow().answer(query)));
    cx.host().answer_held::<Asked<sketch::Sketch>>();
    cx.run_until_parked();
    assert!(says(&cx, "Change 1 · Ada"), "{:?}", cx.texts());
    assert_eq!(cx.field_text("label").as_deref(), Some("Packing"));
}

#[test]
fn a_change_is_told_by_who_made_it_and_what_it_did() {
    let names = view::accounts::Names::default();
    let told = |reason, title: Option<&str>, objects| {
        let mut change = commit(2, "drawn", 4).change;
        change.reason = reason;
        change.title = title.map(str::to_owned);
        change.objects = objects;
        crate::said::change(&change, &names)
    };
    assert_eq!(told(Reason::Edit, None, 1), "#4 · Edited 1 object");
    assert_eq!(told(Reason::Edit, Some("Plan"), 0), "#4 · Named it Plan");
    assert_eq!(told(Reason::Undo(3), None, 2), "#4 · Undid #3");
    assert_eq!(told(Reason::Redo(3), None, 2), "#4 · Redid #3");
}

#[test]
fn a_copy_from_more_is_answered_there_and_can_be_pasted_at_once() {
    let held = Held::default();
    held.borrow_mut().packets.push(commit(2, "drawn", 1));
    let mut cx = on_board(&held);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_focus("paper");
    cx.simulate_key_down("paper", "ctrl-a");
    press(&mut cx, "control-ellipsis");
    assert!(cx.find("paste").is_none(), "nothing was copied yet");
    press(&mut cx, "copy");
    assert_eq!(cx.answers(), [(1, "Copied")]);
    assert!(cx.interactivity("paste").on_click.is_some());
}

#[test]
fn a_shelf_says_it_is_read_then_that_it_is_empty_and_that_a_board_is_on_its_way() {
    const READING: &str = "Reading your boards";
    const EMPTY: &str = "You have made no board yet.";
    let held = Held::default();
    let mut cx = handled(&held);
    cx.host().never::<Asked<sketch::Sketch>>();
    cx.open::<Sketches>();
    go(&mut cx, "");
    seat(&mut cx, 1);
    assert!(cx.is_reading(READING), "{:?}", cx.texts());
    assert!(!cx.has_text(EMPTY));
    let node = held.clone();
    cx.host()
        .handle::<Asked<sketch::Sketch>>(move |query| Ok(node.borrow().answer(query)));
    cx.host().answer_held::<Asked<sketch::Sketch>>();
    cx.run_until_parked();
    assert!(!cx.is_reading(READING));
    assert!(cx.has_text(EMPTY), "{:?}", cx.texts());
    press(&mut cx, "create");
    assert!(cx.interactivity("create").aria.busy);
}
