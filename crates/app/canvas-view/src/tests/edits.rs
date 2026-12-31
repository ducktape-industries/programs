//! A canvas edited by hand on its desk, and what of it is written to the file.
use view::wire::gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

use super::*;

/// One frame with a box in its middle, which holds a field nobody here knows.
pub const BOXED: &str = r#"{"clock":3,"nodes":{"__doc_meta__":{"type":"__doc_meta__","links":{"s":["one"],"one":["r"]}},"s":{"type":"scene","name":"Main"},"one":{"type":"container","name":"One","layout_target_width":400,"layout_target_height":200},"r":{"type":"rectangle","name":"Box","layout_positioning":"absolute","layout_inset_left":100,"layout_inset_top":50,"layout_target_width":200,"layout_target_height":100,"note":"kept"}},"scenes":["s"]}"#;

pub const MIDDLE: (f32, f32) = (400., 300.);

type Put = Rc<RefCell<Vec<Value>>>;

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
            .push(serde_json::from_slice(&bytes).unwrap());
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
fn desk(file: &'static str) -> (TestAppContext, Put) {
    let mut cx = opened(Some(file));
    cx.host().never::<Submit<files_trait::Asked>>();
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    (cx, put)
}

pub fn drags(cx: &mut TestAppContext, from: (f32, f32), by: (f32, f32)) {
    let at = |part: f32| point(from.0 + by.0 * part, from.1 + by.1 * part);
    let moves = |cx: &mut TestAppContext, part: f32, pressed_button| {
        let event = MouseMoveEvent {
            position: at(part),
            pressed_button,
            modifiers: Modifiers::default(),
        };
        cx.simulate_mouse_move(DESK, event);
    };
    moves(cx, 0., None);
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: at(0.),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(DESK, down);
    for part in [0.25, 0.5, 0.75, 1.] {
        moves(cx, part, Some(MouseButton::Left));
    }
    let up = MouseUpEvent {
        button: MouseButton::Left,
        position: at(1.),
        modifiers: Modifiers::default(),
        click_count: 1,
    };
    cx.simulate_mouse_up(DESK, up);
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

fn left_of(saved: &Value) -> f64 {
    let left = &saved["nodes"]["r"]["layout_inset_left"];
    left.as_f64().unwrap_or_else(|| panic!("{saved}"))
}

#[test]
fn a_shape_dragged_is_saved_where_it_is_let_go_and_only_then() {
    let (mut cx, put) = desk(BOXED);
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().clone();
    assert_eq!(saved.len(), 1, "one drag is one write: {saved:?}");
    assert!(left_of(&saved[0]) > 100., "{}", saved[0]);
    let mut before: Value = serde_json::from_str(BOXED).unwrap();
    before["clock"] = json!(4);
    // Where it stands is one fact of five fields.
    for field in ["layout_inset_left", "rotation"] {
        before["nodes"]["r"][field] = saved[0]["nodes"]["r"][field].clone();
    }
    assert_eq!(saved[0], before, "nothing else of the file is another");
}

#[test]
fn a_shape_pressed_and_pressed_again_later_is_dragged_and_not_opened() {
    let (mut cx, put) = desk(BOXED);
    drags(&mut cx, MIDDLE, (0., 0.));
    drags(&mut cx, MIDDLE, (60., 0.));
    let saved = put.borrow().clone();
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert_eq!(saved[0]["nodes"]["r"]["type"], "rectangle");
    assert!(left_of(&saved[0]) > 100., "{}", saved[0]);
}

/// Two fingers move the paper by scrolling the ground under it, so the ground needs room every
/// way. The fake host lays nothing out and tells a sensor whatever a test says, so the room is
/// asked of the engine the app lays out with.
#[test]
fn the_ground_has_room_every_way_for_who_looks_and_who_draws() {
    let mut cx = opened(Some(BOXED));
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
    let (mut cx, put) = desk(BOXED);
    drags(&mut cx, MIDDLE, (0., 0.));
    presses(&mut cx, "escape");
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert_eq!(*put.borrow(), Vec::<Value>::new());
}

#[test]
fn what_is_done_and_undone_before_it_is_saved_leaves_the_file_as_it_was() {
    let (mut cx, put) = desk(BOXED);
    drags(&mut cx, MIDDLE, (60., 0.));
    presses(&mut cx, "backspace");
    presses(&mut cx, "ctrl-z");
    presses(&mut cx, "ctrl-z");
    assert_eq!(put.borrow().len(), 1, "the rest waits for that write");
    cx.simulate_click("canvas/done");
    cx.run_until_parked();
    assert_eq!(looks(&cx), looks(&opened(Some(BOXED))));
}

#[test]
fn a_shape_taken_out_and_brought_back_is_whole() {
    let mut cx = opened(Some(BOXED));
    let put = puts(&cx);
    let files = super::saves::Files::holding(&cx, BOXED);
    goes_to_the_desk(&mut cx);
    drags(&mut cx, MIDDLE, (0., 0.));
    presses(&mut cx, "backspace");
    files.lands(&mut cx);
    let taken = put.borrow().last().unwrap().clone();
    assert!(taken["nodes"].get("r").is_none(), "{taken}");
    assert_eq!(taken["nodes"]["__doc_meta__"]["links"]["one"], json!([]));
    presses(&mut cx, "ctrl-z");
    files.lands(&mut cx);
    let mut before: Value = serde_json::from_str(BOXED).unwrap();
    let back = put.borrow().last().unwrap().clone();
    before["clock"] = back["clock"].clone();
    assert_eq!(back, before, "with the field nobody here knows");
}

#[test]
fn what_this_canvas_cannot_read_stays_in_the_file_where_it_was() {
    const ODD: &str = r#"{"clock":3,"nodes":{"__doc_meta__":{"type":"__doc_meta__","links":{"s":["one"],"one":["r","odd","last"],"odd":["in"]}},"s":{"type":"scene","name":"Main"},"one":{"type":"container","name":"One","layout_target_width":400,"layout_target_height":200},"r":{"type":"rectangle","name":"Box","layout_positioning":"absolute","layout_inset_left":100,"layout_inset_top":50,"layout_target_width":200,"layout_target_height":100},"odd":{"type":"not yet known","name":"Odd"},"in":{"type":"rectangle","name":"In it"},"last":{"type":"rectangle","name":"Last","layout_positioning":"absolute"}},"scenes":["s"]}"#;
    let mut cx = opened(Some(ODD));
    let put = puts(&cx);
    let files = super::saves::Files::holding(&cx, ODD);
    goes_to_the_desk(&mut cx);
    let saved = |put: &Put| {
        let saved = put.borrow().last().unwrap().clone();
        let links = saved["nodes"]["__doc_meta__"]["links"].clone();
        (saved["nodes"].clone(), links)
    };
    drags(&mut cx, MIDDLE, (0., 0.));
    presses(&mut cx, "backspace");
    files.lands(&mut cx);
    let (nodes, links) = saved(&put);
    assert!(nodes.get("r").is_none(), "{nodes}");
    assert_eq!(links["one"], json!(["odd", "last"]));
    let before: Value = serde_json::from_str(ODD).unwrap();
    for id in ["odd", "in"] {
        assert_eq!(nodes[id], before["nodes"][id]);
    }
    presses(&mut cx, "ctrl-z");
    files.lands(&mut cx);
    assert_eq!(
        saved(&put),
        (
            before["nodes"].clone(),
            before["nodes"]["__doc_meta__"]["links"].clone()
        )
    );
    presses(&mut cx, "escape");
    presses(&mut cx, "ctrl-a");
    presses(&mut cx, "backspace");
    files.lands(&mut cx);
    let (nodes, _) = saved(&put);
    assert_eq!(nodes.as_object().unwrap().len(), 2, "{nodes}");
    presses(&mut cx, "ctrl-z");
    files.lands(&mut cx);
    assert_eq!(
        saved(&put).0,
        before["nodes"],
        "it comes back with what it stood in"
    );
}

#[test]
fn the_layers_are_gone_through_by_arrows_and_leave_the_canvas_its_own_keys() {
    let mut cx = opened(Some(BOXED));
    let put = puts(&cx);
    let files = super::saves::Files::holding(&cx, BOXED);
    goes_to_the_desk(&mut cx);
    cx.simulate_focus("canvas/layers");
    for key in ["right", "down", "backspace"] {
        cx.simulate_key_down("canvas/layers", key);
        cx.run_until_parked();
    }
    files.lands(&mut cx);
    let taken = put.borrow().last().unwrap().clone();
    assert!(taken["nodes"].get("one").is_some(), "{taken}");
    assert!(taken["nodes"].get("r").is_none(), "{taken}");
}

#[test]
fn a_hidden_layer_is_named_in_a_colour_that_can_be_read() {
    let hidden = BOXED.replace(r#""note""#, r#""active":false,"note""#);
    let (mut cx, _) = desk(hidden.leak());
    cx.simulate_click("canvas/turns:one");
    cx.run_until_parked();
    assert!(cx.has_text("Box"));
}

#[test]
fn a_layer_pressed_and_dragged_selects_no_words() {
    let (cx, _put) = desk(BOXED);
    assert!(cx.interactivity("canvas/layer:one").consumes_click);
}

#[test]
fn a_shape_drawn_here_has_a_name_no_other_editor_makes() {
    let (mut cx, put) = desk(BOXED);
    presses(&mut cx, "r");
    drags(&mut cx, (260., 240.), (60., 40.));
    let saved = put.borrow().last().cloned().unwrap();
    let nodes = saved["nodes"].as_object().unwrap();
    let new: Vec<&String> = (nodes.keys())
        .filter(|id| !["__doc_meta__", "s", "one", "r"].contains(&id.as_str()))
        .collect();
    assert_eq!(new.len(), 1, "{saved}");
    assert!(new[0].starts_with("070707070707-"), "{new:?}");
}

#[test]
fn leaving_the_desk_draws_the_canvas_as_it_was_edited() {
    let (mut cx, _put) = desk(BOXED);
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

/// `BOXED` with another scene, whose nodes go by the names Grida's editor counts by.
fn counted() -> &'static str {
    let mut file: Value = serde_json::from_str(BOXED).unwrap();
    let there = |name: &str| json!({"type": "container", "name": name, "layout_target_width": 40, "layout_target_height": 40});
    let mut links = serde_json::Map::new();
    for sign in 'a'..='z' {
        for count in 0..4 {
            let id = format!("{sign}{count}");
            file["nodes"][&id] = there(&id);
            links.insert(id, json!([]));
        }
    }
    let ids: Vec<String> = links.keys().cloned().collect();
    file["nodes"]["else"] = json!({"type": "scene", "name": "Elsewhere"});
    file["nodes"]["__doc_meta__"]["links"]["else"] = json!(ids);
    file["scenes"] = json!(["s", "else"]);
    file.to_string().leak()
}

#[test]
fn what_is_made_here_takes_the_place_of_no_node_elsewhere_that_has_its_count_for_a_name() {
    let file = counted();
    let before: Value = serde_json::from_str(file).unwrap();
    let (mut cx, put) = desk(file);
    let files = super::saves::Files::holding(&cx, file);
    let mut count = before["nodes"].as_object().unwrap().len();
    let mut is_there = |cx: &mut TestAppContext, made: usize, what: &str| {
        files.lands(cx);
        count += made;
        let saved = put.borrow().last().cloned().unwrap();
        let nodes = saved["nodes"].as_object().unwrap();
        for (id, node) in before["nodes"].as_object().unwrap() {
            if id != "__doc_meta__" {
                assert_eq!(nodes.get(id), Some(node), "{what}: {id}");
            }
        }
        assert_eq!(nodes.len(), count, "{what}");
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
    let file = BOXED.replace(r#""one""#, r#""f1""#);
    let (mut cx, put) = desk(file.leak());
    cx.simulate_click("canvas/layer:document:f1");
    cx.run_until_parked();
    cx.simulate_focus(DESK);
    presses(&mut cx, "right");
    let saved = put.borrow().last().cloned().unwrap();
    let left = saved["nodes"]["f1"]["layout_inset_left"].as_f64();
    assert_eq!(left, Some(1.), "{saved}");
    assert_eq!(saved["nodes"].as_object().unwrap().len(), 4, "{saved}");
}
