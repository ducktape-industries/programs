//! A board drawn on, connected, read and left with the keys alone, and what is said as it goes.
use super::kept::{Held, framed, go, handled, on_board, receipt, refuse, seat, sent};
use super::*;
use sketch_contract::{End, Side, Target};
use view::Role;
use view::wire::Node;

const STANDS: &str = "sketch-stands-told";

fn drawn(n: u64, words: &str, x: i32) -> Packet {
    let mut packet = commit(1, words, n);
    let area = Area {
        origin: Point { x, y: 0 },
        width: 100,
        height: 50,
    };
    for value in [Value::Text(words.into()), Value::Area(area)] {
        packet.objects[0].object.write(Cell {
            value,
            version: n,
            origin: n,
        });
    }
    packet
}

fn two_steps() -> Held {
    let held = Held::default();
    held.borrow_mut().packets = vec![drawn(1, "Approval", 0), drawn(2, "Done", 300)];
    held
}

fn focused(cx: &TestAppContext) -> &str {
    cx.focused().and_then(Node::key).unwrap_or_default()
}

fn named<'c>(cx: &'c TestAppContext, key: &str) -> &'c str {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.unwrap_or_else(|| panic!("{key} says nothing"))
}

fn told(cx: &TestAppContext, place: &str) -> Option<(Role, String)> {
    let told = cx.node(place).children().first()?.interactivity()?;
    let role = told.role.expect("a told thing has a role");
    let words = told.aria.label.as_deref().expect("a told thing has words");
    Some((role, words.to_owned()))
}

fn says(cx: &TestAppContext, words: &str) {
    let said = told(cx, STANDS).map(|(_, said)| said);
    assert_eq!(said.as_deref(), Some(words));
}

fn key(cx: &mut TestAppContext, on: &str, key: &str) {
    assert_eq!(focused(cx), on, "{key} is pressed there");
    match (on, key) {
        ("paper", "enter") => cx.simulate_enter(on),
        _ => cx.simulate_key_down(on, key),
    }
    cx.run_until_parked();
}

fn press(cx: &mut TestAppContext, on: &str) {
    cx.simulate_focus(on);
    cx.simulate_enter(on);
    cx.run_until_parked();
}

#[test]
fn enter_places_the_shape_in_hand_beside_what_stands_there() {
    let mut cx = handled(&Held::default());
    let editor = cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    cx.simulate_focus("paper");
    for _ in 0..2 {
        key(&mut cx, "paper", "r");
        says(&cx, "Rectangle. Enter places it");
        key(&mut cx, "paper", "enter");
        says(&cx, "Rectangle");
        key(&mut cx, "label", "escape");
    }
    assert_eq!(named(&cx, "paper"), "Drawing. 2 objects");
    cx.update(&editor, |v, _, _| {
        let scene = &v.editor.paper.scene;
        let areas: Vec<Area> = scene
            .objects
            .keys()
            .filter_map(|id| scene.area(*id))
            .collect();
        let [a, b] = areas[..] else {
            panic!("{areas:?}")
        };
        let apart = (a.corner().x < b.origin.x) | (b.corner().x < a.origin.x);
        assert!(apart, "{areas:?}");
    });
    key(&mut cx, "paper", "t");
    key(&mut cx, "paper", "enter");
    assert_eq!(focused(&cx), "label", "a text's words are typed at once");
}

#[test]
fn an_arrow_takes_its_ends_from_the_list_of_shapes() {
    let mut cx = on_board(&two_steps());
    cx.simulate_focus("paper");
    key(&mut cx, "paper", "a");
    says(&cx, "Arrow. Enter chooses its ends");
    key(&mut cx, "paper", "enter");
    assert_eq!(named(&cx, keys::OBJECTS), "Connect from");
    key(&mut cx, keys::OBJECTS, "enter");
    assert_eq!(named(&cx, keys::OBJECTS), "Connect to");
    let asked = told(&cx, "sketch-notice-told");
    assert_eq!(
        asked,
        Some((Role::Status, "Choose the other end".to_owned()))
    );
    key(&mut cx, keys::OBJECTS, "enter");
    assert_eq!(focused(&cx), "paper");
    says(&cx, "Arrow from Approval to Done");
    let ops = sent(&cx);
    let [sketch::Op::Edit { edit, .. }] = &ops[..] else {
        panic!("{ops:?}")
    };
    let Action::Add { kind, values, .. } = &edit.actions[0] else {
        panic!("{edit:?}")
    };
    let bound = |object, side| End::Bound {
        target: Target::Object(object),
        side,
    };
    let ends = [
        Value::Start(bound(1, Side::Right)),
        Value::End(bound(2, Side::Left)),
    ];
    assert_eq!(*kind, Kind::Arrow);
    assert!(values.starts_with(&ends), "{values:?}");
}

#[test]
fn a_connection_left_half_way_is_let_go_and_one_shape_has_nothing_to_join() {
    let mut cx = on_board(&two_steps());
    cx.simulate_focus("paper");
    key(&mut cx, "paper", "l");
    key(&mut cx, "paper", "enter");
    key(&mut cx, keys::OBJECTS, "enter");
    key(&mut cx, keys::OBJECTS, "escape");
    key(&mut cx, "paper", "enter");
    assert_eq!(named(&cx, keys::OBJECTS), "Connect from");
    assert!(sent(&cx).is_empty());

    let held = two_steps();
    held.borrow_mut().packets.truncate(1);
    let mut cx = on_board(&held);
    cx.simulate_focus("paper");
    key(&mut cx, "paper", "a");
    key(&mut cx, "paper", "enter");
    assert_eq!(focused(&cx), "paper");
    let (_, said) = told(&cx, "sketch-notice-told").expect("why nothing opened");
    assert_eq!(said, "Connecting needs two shapes on the board.");
    cx.simulate_seconds(15);
    assert_eq!(told(&cx, "sketch-notice-told"), None);
}

#[test]
fn several_objects_are_chosen_from_the_list_and_the_arrows_move_them_together() {
    let mut cx = on_board(&two_steps());
    cx.simulate_focus("paper");
    key(&mut cx, "paper", "enter");
    assert_eq!(named(&cx, "find-1"), "Rectangle. Approval. Number 1");
    key(&mut cx, keys::OBJECTS, "shift-enter");
    assert_eq!(
        named(&cx, "find-1"),
        "Rectangle. Approval. Chosen. Number 1"
    );
    says(&cx, "Rectangle. Approval");
    key(&mut cx, keys::OBJECTS, "down");
    key(&mut cx, keys::OBJECTS, "shift-enter");
    says(&cx, "2 objects chosen");
    key(&mut cx, keys::OBJECTS, "escape");
    key(&mut cx, "paper", "shift-right");
    let ops = sent(&cx);
    let [sketch::Op::Edit { edit, .. }] = &ops[..] else {
        panic!("{ops:?}")
    };
    let by = design::spacing::BLOCK as i32;
    let moved = edit.actions.iter().filter_map(|action| match action {
        Action::Move { object, to } => Some((*object, to.x)),
        _ => None,
    });
    assert_eq!(moved.collect::<Vec<_>>(), [(1, by), (2, 300 + by)]);
    key(&mut cx, "paper", "escape");
    says(&cx, "Nothing chosen");
    key(&mut cx, "paper", "enter");
    key(&mut cx, keys::OBJECTS, "enter");
    says(&cx, "Rectangle. Done");
    assert_eq!(
        focused(&cx),
        "paper",
        "the chosen one is worked on from there"
    );
}

#[test]
fn a_press_by_key_leaves_the_keys_on_its_button_or_takes_them_to_what_opened() {
    let mut cx = on_board(&two_steps());
    press(&mut cx, "control-zoom-in");
    assert_eq!(focused(&cx), "control-zoom-in");
    press(&mut cx, "control-ellipsis");
    cx.simulate_bounds("control-ellipsis-anchor", (196., 718.), (28., 28.));
    cx.run_until_parked();
    assert_eq!(focused(&cx), "sketch-menu");
    key(&mut cx, "sketch-menu", "enter");
    assert_eq!(focused(&cx), "dismiss");
    press(&mut cx, "dismiss");
    assert_eq!(focused(&cx), "paper");
    key(&mut cx, "paper", "ctrl-a");
    press(&mut cx, "style-size");
    assert_eq!(focused(&cx), "choices");
    key(&mut cx, "choices", "escape");
    assert_eq!(focused(&cx), "paper");
    cx.simulate_clicks("control-zoom-in", 1);
    cx.run_until_parked();
    assert_eq!(
        focused(&cx),
        "paper",
        "a pointer's press leaves the paper the keys"
    );
}

#[test]
fn a_framed_board_gives_the_keys_to_the_paper_and_back_to_its_button() {
    let (mut cx, _) = open(true, true);
    press(&mut cx, "edit");
    assert_eq!(focused(&cx), "paper");
    press(&mut cx, "finish");
    assert_eq!(focused(&cx), "edit");
}

#[test]
fn a_refusal_is_told_at_once() {
    let mut cx = on_board(&Held::default());
    cx.simulate_focus("paper");
    key(&mut cx, "paper", "r");
    key(&mut cx, "paper", "enter");
    refuse(&mut cx, "invalid", "the board is full");
    let (role, why) = told(&cx, "sketch-notice-told").expect("the refusal");
    assert_eq!(role, Role::Alert);
    assert!(why.contains("the board is full"), "{why}");
    says(&cx, "Nothing chosen");
}

pub(super) fn boards(ids: [u64; 2]) -> Vec<Board> {
    let board = |id| Board {
        id,
        title: format!("Board {id}"),
        titled: 0,
        title_origin: 0,
        last: 0,
        change: 0,
    };
    ids.map(board).to_vec()
}

fn on_my_boards() -> TestAppContext {
    let held = Held::default();
    held.borrow_mut().boards = boards([8, 9]);
    on_the_boards_of(&held)
}

pub(super) fn on_the_boards_of(held: &Held) -> TestAppContext {
    let mut cx = handled(held);
    cx.open::<Sketches>();
    go(&mut cx, "");
    seat(&mut cx, 1);
    framed(&mut cx);
    cx
}

#[test]
fn a_board_that_is_not_made_leaves_the_keys_where_the_person_went_on() {
    let mut cx = on_my_boards();
    press(&mut cx, "create");
    refuse(&mut cx, "invalid", "no room");
    assert_eq!(focused(&cx), "create");
    let mut cx = on_my_boards();
    press(&mut cx, "create");
    cx.simulate_focus("boards-list");
    key(&mut cx, "boards-list", "down");
    refuse(&mut cx, "invalid", "no room");
    assert_eq!(focused(&cx), "boards-list");
}

#[test]
fn the_first_key_on_a_new_board_is_heard_whatever_pressed_new_board() {
    for is_by_key in [false, true] {
        let mut cx = on_my_boards();
        match is_by_key {
            true => press(&mut cx, "create"),
            false => cx.simulate_press("create"),
        }
        cx.run_until_parked();
        let made = || Ok(view::testing::applied(abi::encode(&receipt(0))));
        cx.host().handle::<Submit<sketch::Sketch>>(move |_| made());
        cx.host().answer_held::<Submit<sketch::Sketch>>();
        cx.run_until_parked();
        key(&mut cx, "paper", "r");
        says(&cx, "Rectangle. Enter places it");
    }
}

#[test]
fn space_gives_the_hand_until_it_comes_up_though_the_paper_keeps_its_clicks() {
    let mut cx = handled(&two_steps());
    let editor = cx.open::<Sketches>();
    go(&mut cx, "7");
    seat(&mut cx, 1);
    framed(&mut cx);
    cx.simulate_focus("paper");
    let has_the_hand = |cx: &mut TestAppContext| cx.update(&editor, |v, _, _| v.editor.hand.space);
    key(&mut cx, "paper", "space");
    assert!(has_the_hand(&mut cx));
    let paper = cx.interactivity("paper");
    let is_heard_before_the_click = paper.capture_key_up.is_some();
    assert!(paper.consumes_click & is_heard_before_the_click);
    cx.simulate_key_up("paper", "space");
    assert!(!has_the_hand(&mut cx));
}

#[test]
fn the_paper_is_framed_as_it_gets_the_keys_and_no_more_once_it_hears_one() {
    let mut cx = on_board(&Held::default());
    let is_framed = |cx: &TestAppContext| {
        let shown = cx.interactivity("paper").focus_visible;
        let shown = shown.expect("how it shows that it has the keys");
        cx.styles()[shown].box_shadow.is_some()
    };
    for _ in 0..2 {
        cx.simulate_focus("paper");
        cx.run_until_parked();
        assert!(is_framed(&cx));
        key(&mut cx, "paper", "h");
        key(&mut cx, "paper", "v");
        assert!(!is_framed(&cx));
        cx.simulate_focus("control-zoom-in");
        cx.run_until_parked();
    }
}

#[test]
fn my_boards_are_one_tab_stop_and_enter_takes_the_keys_to_the_board() {
    let mut cx = on_my_boards();
    assert_eq!(cx.interactivity("boards-head").role, Some(Role::Heading));
    cx.simulate_focus("create");
    cx.simulate_tab(true);
    key(&mut cx, "boards-list", "down");
    assert!(cx.interactivity("board-9").aria.active_descendant);
    key(&mut cx, "boards-list", "enter");
    assert_eq!(focused(&cx), "paper");
    assert_eq!(names_shown(&cx).pop().as_deref(), Some("Board 9"));
}

#[test]
fn with_no_account_the_boards_are_opened_and_none_is_made() {
    let mut cx = on_my_boards();
    cx.host().stream::<HostSession>().send(Identity {
        chain_id: "example#0a1b2c3d".into(),
        ..Identity::default()
    });
    cx.run_until_parked();
    assert!(cx.find("create").is_none());
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.has_text("You can only read here."), "{:?}", cx.texts());
    assert!(cx.find("boards-nobody-account").is_none());
}

#[test]
fn new_board_stands_beside_the_words_and_a_press_on_a_board_opens_it() {
    fn row_with<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
        let holds = node.children().iter().any(|it| it.key() == Some(key));
        let within = || node.children().iter().find_map(|it| row_with(it, key));
        holds.then_some(node).or_else(within)
    }
    let mut cx = on_my_boards();
    let row = row_with(cx.root(), "create").expect("New board");
    let stands_first = row.children()[0].key() == Some("create");
    assert!(!stands_first, "a row of its own reads as one more board");
    cx.simulate_click("board-9");
    cx.run_until_parked();
    assert!(cx.find("boards-list").is_none());
    assert_eq!(names_shown(&cx).pop().as_deref(), Some("Board 9"));
}

#[test]
fn a_link_that_names_no_board_says_so_over_my_boards_until_one_is_opened() {
    for touch in [false, true] {
        let mut cx = on_my_boards();
        cx.simulate_touch(touch);
        cx.simulate_link_to_nothing("nowhere");
        cx.simulate_click("board-9");
        cx.run_until_parked();
        assert!(cx.find(design::OPENS_NOTHING).is_none(), "touch {touch}");
    }
}

#[test]
fn a_board_pressed_with_the_key_held_is_the_hosts_to_open_and_the_list_stays() {
    let mut cx = on_my_boards();
    cx.simulate_click_with("board-9", view::Modifiers::control());
    cx.run_until_parked();
    let board = "duck://example-0a1b2c3d/@ducktape-industries/sketch/9";
    assert_eq!(cx.opened_by_the_host(), [board]);
    assert!(cx.find("boards-list").is_some(), "{:?}", cx.texts());
}

#[test]
fn at_the_largest_letters_every_tool_is_slid_to() {
    let (mut cx, _) = open(false, true);
    cx.simulate_touch(true);
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    for tools in ["sketch-tools", "sketch-actions"] {
        let island = cx.style(tools);
        assert_eq!(island.overflow.x, Some(view::wire::gpui::Overflow::Scroll));
        assert_eq!(island.max_size.width, Some(view::relative(1.).into()));
    }
}
