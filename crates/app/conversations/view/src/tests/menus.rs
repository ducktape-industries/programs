//! A message menu hangs where it was asked for: a press's point in the window, or the keys'
//! spot in its pane, and keeps it through each menu it turns into.
use super::*;
use view::wire::{AnchoredPositionMode, Node};

const MORE: &str = "chat-room-message-action-focus";
const PICKER: &str = "chat-room-message-reaction-frame";

pub(super) fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

fn hung(node: &Node, key: &str) -> Option<AnchoredPositionMode> {
    let within = node.children().iter().find_map(|child| hung(child, key));
    match node {
        Node::Anchored { position_mode, .. } if within.is_none() && holds(node, key) => {
            Some(*position_mode)
        }
        _ => within,
    }
}

#[test]
fn a_menu_the_keys_open_hangs_in_its_pane_through_the_menu_it_turns_into() {
    let (mut cx, _view, _) = opened();
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    assert_eq!(hung(cx.root(), MORE), Some(AnchoredPositionMode::Local));
    cx.simulate_click("chat-menu-add-reaction");
    cx.run_until_parked();
    assert_eq!(hung(cx.root(), PICKER), Some(AnchoredPositionMode::Local));
}

#[test]
fn a_menu_a_press_opens_hangs_at_the_press_through_the_menu_it_turns_into() {
    let (mut cx, view, _) = opened();
    let event = view::MouseDownEvent {
        button: view::MouseButton::Right,
        position: view::Point {
            x: view::px(700.),
            y: view::px(300.),
        },
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down("chat-message-m3-row", event);
    cx.run_until_parked();
    assert_eq!(hung(cx.root(), MORE), Some(AnchoredPositionMode::Window));
    cx.simulate_click("chat-menu-add-reaction");
    cx.run_until_parked();
    assert_eq!(hung(cx.root(), PICKER), Some(AnchoredPositionMode::Window));
    view.read(|chat| {
        let at = chat.menu.as_ref().map(|menu| menu.at);
        assert_eq!(at, Some((700., 300.)));
    });
}

#[test]
fn what_a_menu_holds_comes_once_its_ground_has_opened() {
    let content = |cx: &TestAppContext| cx.interactivity("chat-menu-content").motion.clone();
    let (mut cx, _view, _) = opened();
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    assert_eq!(content(&cx), None, "each row of a menu comes in its turn");
    cx.simulate_click("chat-menu-add-reaction");
    cx.run_until_parked();
    assert!(content(&cx).is_some_and(|comes| comes.enter.is_some()));
    for mode in [
        crate::Mode::Reactions,
        crate::Mode::Delete,
        crate::Mode::Profile,
    ] {
        let (mut cx, view, _) = opened();
        cx.update(&view, |chat, window, cx| {
            chat.open_menu(Pane::Timeline, 1, mode, crate::Spot::Keys, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(content(&cx).is_some_and(|comes| comes.enter.is_some()));
    }
}

#[test]
fn a_reader_that_stands_on_a_message_opens_its_menu_from_there() {
    let (mut cx, _view, _) = opened();
    let asks = view::wire::Action::ShowContextMenu;
    cx.simulate_a11y_action("chat-message-m3", asks, None);
    cx.run_until_parked();
    assert!(holds(cx.root(), MORE));
}

#[test]
fn what_deletes_a_message_is_named_by_what_it_does_to_everyone() {
    for (touch, dialog) in [(false, "chat-menu-overlay"), (true, "chat-delete-overlay")] {
        let (mut cx, view, _) = opened();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.update(&view, |chat, window, cx| {
            let from = crate::Spot::Keys;
            chat.open_menu(Pane::Timeline, 1, crate::Mode::Delete, from, window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        let Some(Node::Overlay { label, .. }) = cx.find(dialog) else {
            panic!("{dialog}")
        };
        assert_eq!(label.as_deref(), Some(crate::words::DELETE_ASKED.said()));
    }
}

#[test]
fn a_menu_in_a_small_window_scrolls_to_the_item_the_keys_reach() {
    let (mut cx, _view, _) = opened();
    cx.simulate_resize(353., 289.);
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    let scrolls = format!("{:?}", cx.style("chat-menu-actions").overflow.y);
    assert_eq!(scrolls, "Some(Scroll)");
    for _ in 0..3 {
        cx.simulate_key_down(MORE, "down");
    }
    cx.run_until_parked();
    let asked = cx.host().requests::<view::methods::HostWidget>();
    let over = asked.iter().rev().find_map(|asked| match asked {
        view::wire::WidgetCommand::ScrollTo { y, .. } => Some(*y),
        _ => None,
    });
    assert!(over.is_some_and(|over| over > 0.), "{asked:?}");
}

#[test]
fn a_pointer_on_a_menus_item_takes_the_keys_there_and_scrolls_nothing() {
    let (mut cx, view, _) = opened();
    cx.simulate_resize(353., 289.);
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    let asked = cx.host().requests::<view::methods::HostWidget>().len();
    cx.simulate_hover("chat-menu-delete", true);
    cx.run_until_parked();
    let asks = cx.host().requests::<view::methods::HostWidget>().len();
    assert_eq!(asks, asked, "the items stay under the pointer");
    cx.simulate_key_down(MORE, "enter");
    cx.run_until_parked();
    view.read(|chat| {
        let mode = chat.menu.as_ref().map(|menu| menu.mode);
        assert_eq!(mode, Some(crate::Mode::Delete));
    });
}

#[test]
fn a_reader_who_cannot_write_is_offered_no_quote_to_write_and_no_empty_thread() {
    let offered = |account: Option<u64>, seq: u64| {
        let talk = Talk::new();
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..row(4, 8, "under the second")
        });
        let (mut cx, _view, _) = open_on(talk, |_| {});
        let route = conversations::link::path(&Address::of(a_page()), None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        cx.host().stream::<HostSession>().send(Session {
            account,
            ..session()
        });
        cx.run_until_parked();
        let asks = view::wire::Action::ShowContextMenu;
        cx.simulate_a11y_action(&format!("chat-message-m{seq}"), asks, None);
        cx.run_until_parked();
        assert!(holds(cx.root(), MORE));
        ["quote", "copy-quote", "reply"].map(|item| cx.find(&format!("chat-menu-{item}")).is_some())
    };
    assert_eq!(offered(Some(7), 3), [true, true, true]);
    assert_eq!(offered(None, 3), [false, true, false]);
    assert_eq!(offered(None, 2), [false, true, true], "replies to read");
}

#[test]
fn a_tap_on_a_details_summary_opens_it_and_no_menu_of_its_message() {
    let log = conversations::Block::Details {
        summary: Vec::new(),
        blocks: vec![conversations::Block::paragraph("line one")],
    };
    let talk = Talk::new();
    talk.rows.borrow_mut().push(MsgRow {
        blocks: vec![log],
        ..row(4, 8, "")
    });
    let (mut cx, view, _) = open_on(talk, |_| {});
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    cx.simulate_enter("chat-message-m4-block-0-summary");
    cx.run_until_parked();
    assert!(cx.has_text("line one"), "{:?}", cx.texts());
    view.read(|chat| assert!(chat.menu.is_none()));
}

fn waits(node: &Node) -> Vec<u32> {
    let motion = (node.interactivity()).and_then(|own| own.motion.as_deref());
    let enter = motion.and_then(|motion| motion.enter.as_ref());
    let own = enter.map(|enter| enter.timing.delay_ms);
    let within = node.children().iter().flat_map(waits);
    own.into_iter().chain(within).collect()
}

#[test]
fn the_items_nearest_the_press_come_first_whether_the_menu_opens_down_or_up() {
    for (y, opens_up) in [(20., false), (590., true)] {
        let (mut cx, _view, _) = opened();
        cx.simulate_resize(800., 600.);
        let event = view::MouseDownEvent {
            button: view::MouseButton::Right,
            position: view::Point {
                x: view::px(100.),
                y: view::px(y),
            },
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        };
        cx.simulate_mouse_down("chat-message-m2-row", event);
        cx.run_until_parked();
        let actions = cx.node("chat-menu-actions");
        let report = actions
            .children()
            .iter()
            .find(|part| holds(part, "chat-menu-report"))
            .expect("Report in another person's menu");
        assert_eq!(report.children().len(), 2, "the rule and the action");
        assert_eq!(waits(report).len(), 1, "one entrance for both");
        let waits = waits(cx.node("chat-menu-content"));
        assert!(waits.len() > 2, "{waits:?}");
        let from_the_press: Vec<u32> = match opens_up {
            true => waits.iter().rev().copied().collect(),
            false => waits,
        };
        let in_turn = from_the_press.is_sorted_by(|before, after| before < after);
        assert!(in_turn, "{y}: {from_the_press:?}");
    }
}
