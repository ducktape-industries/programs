//! A box in the flow leaves the wheel to what it stands in. One that `occlude`s keeps it, so a scroller
//! inside it that comes to its end hands it on to nobody: only what floats does that. It holds with
//! nothing around the box that scrolls, since what is around a view shown in another is not in its frame.
use gpui::{Overflow, Position};

use super::chain;
use crate::wire::{Node, Styles};

pub(crate) fn assert_boxes_leave_the_wheel(tree: &Node, styles: &Styles) {
    let style = |node: &Node| node.style().and_then(|id| styles.get(id));
    let floats = |around: &[&Node], node: &Node| match (around.last(), node) {
        (_, Node::Anchored { .. } | Node::Deferred { .. } | Node::Sheet { .. }) => true,
        (Some(Node::Overlay { children, .. }), modal) if !std::ptr::eq(&children[0], modal) => true,
        _ => style(node).is_some_and(|style| style.position == Some(Position::Absolute)),
    };
    let scrolls = |node: &Node| match node {
        Node::List { .. } | Node::UniformList { .. } => true,
        node => style(node).is_some_and(|style| {
            let ways = [style.overflow.x, style.overflow.y];
            ways.contains(&Some(Overflow::Scroll))
        }),
    };
    let mut keep_it = Vec::new();
    chain(tree, &mut |chain| {
        let [around @ .., boxed] = chain else {
            return false;
        };
        if !(boxed.interactivity()).is_some_and(|hears| hears.occlude) {
            return false;
        }
        let floor = (0..chain.len()).rfind(|at| floats(&chain[..*at], chain[*at]));
        let is_in_the_flow =
            floor.is_none_or(|floor| around[floor..].iter().any(|node| scrolls(node)));
        if is_in_the_flow {
            let path = chain.iter().filter_map(|node| node.key());
            keep_it.push(path.collect::<Vec<_>>().join(" > "));
        }
        false
    });
    assert!(
        keep_it.is_empty(),
        "a box in the flow keeps the wheel from what it stands in: \
         `block_mouse_except_scroll` in place of `occlude` (README, \"What is gpui and what \
         is ours\"): {keep_it:#?}"
    );
}
