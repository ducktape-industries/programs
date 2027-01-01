//! A canvas edited by hand on its desk, and what of it is written to the file.
use view::wire::gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

use super::*;
use canvas_document::testing::{of_a_newer_grida, put};
use grida::node::schema::Node as Record;

/// One frame with a box in it, whose corner is here.
fn boxed_at([x, y]: [f32; 2]) -> Document {
    let one = container("one", [0., 0., 400., 200.], |_| {}).called("One");
    let inner = rectangle("r", [x, y, 200., 100.], |_| {}).called("Box");
    canvas([("s", vec![one.with([inner])])])
}

/// One frame with a box in its middle.
pub fn boxed() -> Document {
    boxed_at([100., 50.])
}

pub const MIDDLE: (f32, f32) = (400., 300.);

type Put = Rc<RefCell<Vec<Document>>>;

/// The documents put since, in turn.
pub fn puts(cx: &TestAppContext) -> Put {
    let put = Put::default();
    let seen = put.clone();
    cx.host().ends::<OpPut>(move |asked| {
        let bytes: Vec<u8> = (asked.blobs.iter())
            .flat_map(|blob| match &blob.body {
                BlobBody::Bytes(bytes) => bytes.clone(),
                other => panic!("a canvas is put as its bytes: {other:?}"),
            })
            .collect();
        seen.borrow_mut()
            .push(Document::read(&bytes, &Document::default()).unwrap());
        Ok(Putting::Held(vec![[9; 32]; asked.blobs.len()]))
    });
    put
}

pub fn goes_to_the_desk(cx: &mut TestAppContext) {
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![7; len as usize]));
    cx.simulate_click("canvas/edit");
    cx.run_until_parked();
    laid_out(cx);
}

/// The desk of the canvas at `MAIN`, whose saves files never end.
fn desk(document: &Document) -> (TestAppContext, Put) {
    let mut cx = opened(Some(file(document)));
    cx.host().never::<Submit<files_trait::Asked>>();
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    (cx, put)
}

pub fn drags(cx: &mut TestAppContext, from: (f32, f32), by: (f32, f32)) {
    drags_on(cx, DESK, from, by);
}

pub fn drags_on(cx: &mut TestAppContext, paper: &str, from: (f32, f32), by: (f32, f32)) {
    let at = |part: f32| point(from.0 + by.0 * part, from.1 + by.1 * part);
    let moves = |cx: &mut TestAppContext, part: f32, pressed_button| {
        let event = MouseMoveEvent {
            position: at(part),
            pressed_button,
            modifiers: Modifiers::default(),
        };
        cx.simulate_mouse_move(paper, event);
    };
    moves(cx, 0., None);
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: at(0.),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(paper, down);
    for part in [0.25, 0.5, 0.75, 1.] {
        moves(cx, part, Some(MouseButton::Left));
    }
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: at(1.),
        modifiers: Modifiers::default(),
        click_count: 1,
    };
    cx.simulate_mouse_up(paper, up);
    cx.run_until_parked();
}

fn presses(cx: &mut TestAppContext, key: &str) {
    cx.simulate_key_down(DESK, key);
    cx.run_until_parked();
}

/// How all that stands on the paper looks, in the order it is drawn.
fn looks(cx: &TestAppContext) -> Vec<String> {
    let mut looks = Vec::new();
    let mut left = vec![cx.find(PAPER).expect("a paper")];
    while let Some(node) = left.pop() {
        looks.extend(
            node.style()
                .map(|style| format!("{:?}", cx.styles()[style])),
        );
        left.extend(node.children().iter().rev());
    }
    looks
}

fn corner_of(saved: &Document, id: &str) -> [f32; 2] {
    canvas_document::fields::corner(saved.nodes[id].record())
}

#[test]
fn a_shape_dragged_is_saved_where_it_is_let_go_and_only_then() {
    let (mut cx, put) = desk(&boxed());
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().clone();
    assert_eq!(saved.len(), 1, "one drag is one write: {saved:?}");
    let [left, top] = corner_of(&saved[0], "r");
    assert!(left > 100., "{left}");
    let is_all = saved[0] == boxed_at([left, top]);
    assert!(is_all, "nothing else of the file is another: {saved:?}");
}

#[test]
fn a_shape_pressed_and_pressed_again_later_is_dragged_and_not_opened() {
    let (mut cx, put) = desk(&boxed());
    drags(&mut cx, MIDDLE, (0., 0.));
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().clone();
    assert_eq!(saved.len(), 1, "{saved:?}");
    let record = saved[0].nodes["r"].record();
    assert!(matches!(record, Record::Rectangle(_)), "{record:?}");
    assert!(corner_of(&saved[0], "r")[0] > 100., "{record:?}");
}

/// Two fingers move the paper by scrolling the ground under it, so the ground needs room every
/// way. The fake host lays nothing out and tells a sensor whatever a test says, so the room is
/// asked of the engine the app lays out with.
#[test]
fn the_ground_has_room_every_way_for_who_looks_and_who_draws() {
    let mut cx = opened(Some(file(&boxed())));
    for draws in [false, true] {
        if draws {
            goes_to_the_desk(&mut cx);
        }
        let laid = view::testing::laid::laid_within(cx.root(), cx.styles(), (800., 600.));
        let ground = laid.place("canvas/ground").unwrap();
        let whole = laid.place("canvas/ground-bounds").unwrap();
        let room = [
            whole.width() - ground.width(),
            whole.height() - ground.height(),
        ];
        assert!(
            room.iter().all(|room| *room >= stage::ROOM),
            "{draws}: {room:?}"
        );
    }
}

#[test]
fn a_shape_pressed_and_not_moved_writes_nothing() {
    let (mut cx, put) = desk(&boxed());
    drags(&mut cx, MIDDLE, (0., 0.));
    presses(&mut cx, "escape");
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert_eq!(*put.borrow(), Vec::<Document>::new());
}

#[test]
fn what_is_done_and_undone_before_it_is_saved_leaves_the_file_as_it_was() {
    let (mut cx, put) = desk(&boxed());
    drags(&mut cx, MIDDLE, (60., 0.));
    presses(&mut cx, "backspace");
    presses(&mut cx, "ctrl-z");
    presses(&mut cx, "ctrl-z");
    assert_eq!(put.borrow().len(), 1, "the rest waits for that write");
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert_eq!(looks(&cx), looks(&opened(Some(file(&boxed())))));
}

#[test]
fn a_shape_taken_out_and_brought_back_is_whole() {
    let before = boxed();
    let mut cx = opened(Some(file(&before)));
    let put = puts(&cx);
    let files = super::saves::Files::holding(&cx, file(&before));
    goes_to_the_desk(&mut cx);
    drags(&mut cx, MIDDLE, (0., 0.));
    presses(&mut cx, "backspace");
    files.lands(&mut cx);
    let taken = put.borrow().last().unwrap().clone();
    assert!(!taken.nodes.contains_key("r"), "{taken:?}");
    assert!(taken.children("one").is_empty());
    presses(&mut cx, "ctrl-z");
    files.lands(&mut cx);
    assert_eq!(put.borrow().last(), Some(&before));
}

#[test]
fn a_canvas_with_something_a_newer_grida_put_there_is_shown_and_not_edited() {
    let newer = of_a_newer_grida(&boxed(), "r");
    let cx = opened(Some(newer.leak()));
    assert_eq!(frames_drawn(&cx), ["one"]);
    let said = "Shown without: parts that can't be read";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("canvas/edit").aria.disabled, Some(true));
}

#[test]
fn the_layers_are_gone_through_by_arrows_and_leave_the_canvas_its_own_keys() {
    let boxed = file(&boxed());
    let mut cx = opened(Some(boxed));
    let put = puts(&cx);
    let files = super::saves::Files::holding(&cx, boxed);
    goes_to_the_desk(&mut cx);
    cx.simulate_focus("canvas/layers");
    for key in ["right", "down", "backspace"] {
        cx.simulate_key_down("canvas/layers", key);
        cx.run_until_parked();
    }
    files.lands(&mut cx);
    let taken = put.borrow().last().unwrap().clone();
    assert!(taken.nodes.keys().eq(["one"]), "{taken:?}");
}

#[test]
fn a_hidden_layer_is_named_in_a_colour_that_can_be_read() {
    let hidden = rectangle("r", [100., 50., 200., 100.], |hidden| hidden.active = false);
    let one = container("one", [0., 0., 400., 200.], |_| {}).with([hidden.called("Box")]);
    let (mut cx, _) = desk(&canvas([("s", vec![one])]));
    cx.simulate_click("canvas/turns:one");
    cx.run_until_parked();
    assert!(cx.has_text("Box"));
}

#[test]
fn a_layer_pressed_and_dragged_selects_no_words() {
    let (cx, _put) = desk(&boxed());
    assert!(cx.interactivity("canvas/layer:one").consumes_click);
}

#[test]
fn a_shape_drawn_here_has_a_name_no_other_editor_makes() {
    let (mut cx, put) = desk(&boxed());
    presses(&mut cx, "r");
    drags(&mut cx, (260., 240.), (60., 40.));
    let saved = put.borrow().last().cloned().unwrap();
    let new: Vec<&String> = (saved.nodes.keys())
        .filter(|id| !["one", "r"].contains(&id.as_str()))
        .collect();
    assert_eq!(new.len(), 1, "{saved:?}");
    assert!(new[0].starts_with("070707070707-"), "{new:?}");
}

#[test]
fn leaving_the_desk_draws_the_canvas_as_it_was_edited() {
    let (mut cx, _put) = desk(&boxed());
    let place = |cx: &TestAppContext| format!("{:?}", cx.styles());
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    let before = place(&cx);
    goes_to_the_desk(&mut cx);
    drags(&mut cx, MIDDLE, (60., 0.));
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert!(cx.find(PAPER).is_some());
    assert_ne!(place(&cx), before);
}

/// The box in its frame beside another scene, whose nodes go by the names Grida's editor counts by.
fn counted() -> Document {
    let ids = ('a'..='z').flat_map(|sign| (0..4).map(move |count| format!("{sign}{count}")));
    let there = ids.map(|id| container(&id, [0., 0., 40., 40.], |_| {}).called(&id));
    let mut counted = canvas([("s", Vec::new()), ("else", there.collect())]);
    let one = container("one", [0., 0., 400., 200.], |_| {}).called("One");
    let inner = rectangle("r", [100., 50., 200., 100.], |_| {}).called("Box");
    put(&mut counted, "s", [one.with([inner])]);
    counted
}

#[test]
fn what_is_made_here_takes_the_place_of_no_node_elsewhere_that_has_its_count_for_a_name() {
    let before = counted();
    let (mut cx, put) = desk(&before);
    let files = super::saves::Files::holding(&cx, file(&before));
    let mut count = before.nodes.len();
    let mut is_there = |cx: &mut TestAppContext, made: usize, what: &str| {
        files.lands(cx);
        count += made;
        let saved = put.borrow().last().cloned().unwrap();
        for (id, node) in &before.nodes {
            assert_eq!(saved.nodes.get(id), Some(node), "{what}: {id}");
        }
        assert_eq!(saved.nodes.len(), count, "{what}");
    };
    presses(&mut cx, "r");
    drags(&mut cx, (260., 240.), (60., 40.));
    is_there(&mut cx, 1, "a box drawn");
    presses(&mut cx, "ctrl-d");
    is_there(&mut cx, 1, "it again");
    presses(&mut cx, "ctrl-g");
    is_there(&mut cx, 1, "a group of it");
}

#[test]
fn a_frame_named_by_a_count_is_edited_under_its_name() {
    let one = container("f1", [0., 0., 400., 200.], |_| {}).called("One");
    let (mut cx, put) = desk(&canvas([("s", vec![one])]));
    cx.simulate_click("canvas/layer:document:f1");
    cx.run_until_parked();
    cx.simulate_focus(DESK);
    presses(&mut cx, "right");
    let saved = put.borrow().last().cloned().unwrap();
    assert_eq!(corner_of(&saved, "f1"), [1., 0.]);
    assert_eq!(saved.nodes.len(), 1, "{saved:?}");
}

/// Snapped to what nobody sees, a thing would stand off for no reason anybody could find. And Grida
/// tries every pair of what it is given against every other.
#[test]
fn a_thing_snaps_to_what_is_in_sight_and_to_nothing_else() {
    let comes_to = |across: f32| {
        let inner = rectangle("r", [100., 70., 200., 100.], |_| {});
        let other = rectangle("other", [across, 82., 20., 100.], |_| {});
        let one = container("one", [0., 0., 400., 200.], |_| {});
        let (mut cx, put) = desk(&canvas([("s", vec![one.with([inner, other])])]));
        // At the zoom that shows the frame whole that is not quite eleven down.
        drags(&mut cx, MIDDLE, (60., 20.));
        let saved = put.borrow();
        corner_of(&saved[0], "r")[1]
    };
    assert_eq!([comes_to(350.), comes_to(900.)], [82., 81.]);
}
