//! A style the pointer decides (hover, group hover, file drag over) may change how a node looks,
//! never whether it is laid out: gpui prepaints before it hit-tests the pointer and paints after.
use gpui::{StyleRefinement, Styled};
use view_wire::{
    ContainerNode, Frame, GroupRefinement, Interactivity, Interner, Node, Refused, Styles,
};

fn frame(interactivity: impl FnOnce(&mut Interner) -> Interactivity) -> Frame {
    let mut styles = Interner::default();
    let laid_out = styles.intern(&StyleRefinement::default().flex());
    let interactivity = interactivity(&mut styles);
    Frame {
        root: Some(Node::Container(ContainerNode {
            id: None,
            style: laid_out,
            interactivity: Some(Box::new(interactivity)),
            children: Vec::new(),
        })),
        styles: styles.unsent(),
        ..Default::default()
    }
}

fn refusal(mut frame: Frame) -> Option<Refused> {
    let refused = view_wire::sanitize(&mut frame, &mut Styles::default()).err();
    refused.map(|refused| refused.reason().clone())
}

const LAID_OUT_BY_POINTER: Refused = Refused::Invalid("a style the pointer decides sets display");

#[test]
fn a_hover_that_shows_a_hidden_node_is_refused() {
    let shown = frame(|styles| Interactivity {
        hover: Some(styles.intern(&StyleRefinement::default().flex())),
        ..Default::default()
    });
    assert_eq!(refusal(shown), Some(LAID_OUT_BY_POINTER));
}

#[test]
fn a_group_hover_that_shows_a_hidden_node_is_refused() {
    let shown = frame(|styles| Interactivity {
        group_hover: Some(GroupRefinement {
            group: "row".into(),
            style: styles.intern(&StyleRefinement::default().flex()),
        }),
        ..Default::default()
    });
    assert_eq!(refusal(shown), Some(LAID_OUT_BY_POINTER));
}

#[test]
fn a_file_drag_over_that_hides_a_node_is_refused() {
    let hidden = frame(|styles| Interactivity {
        file_drag_over: Some(styles.intern(&StyleRefinement::default().hidden())),
        ..Default::default()
    });
    assert_eq!(refusal(hidden), Some(LAID_OUT_BY_POINTER));
}

#[test]
fn a_hover_that_shows_an_invisible_node_is_drawn() {
    let shown = frame(|styles| Interactivity {
        hover: Some(styles.intern(&StyleRefinement::default().visible())),
        group_hover: Some(GroupRefinement {
            group: "row".into(),
            style: styles.intern(&StyleRefinement::default().visible()),
        }),
        ..Default::default()
    });
    assert_eq!(refusal(shown), None);
}

#[test]
fn a_press_that_lays_a_node_out_is_drawn() {
    let pressed = frame(|styles| Interactivity {
        active: Some(styles.intern(&StyleRefinement::default().flex())),
        ..Default::default()
    });
    assert_eq!(refusal(pressed), None);
}
