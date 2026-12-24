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
