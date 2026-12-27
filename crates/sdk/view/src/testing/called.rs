//! Whether a control that its view gives no name shows words to be called by: the app makes its name of
//! the words it holds, and leaves out those drawn `invisible()`.
use super::{chain, is_unseen, texts};
use crate::wire::{Node, Styles};

fn shows_words(node: &Node, styles: &Styles) -> bool {
    match node {
        Node::Text(_) | Node::RichText { .. } => {
            let words = texts(Some(node)).concat();
            !words.trim().is_empty()
        }
        _ => {
            let mut seen = (node.children().iter()).filter(|child| !is_unseen(&[*child], styles));
            seen.any(|child| shows_words(child, styles))
        }
    }
}

fn is_called_by_its_words(node: &Node) -> bool {
    let Node::Container(_) = node else {
        return false;
    };
    node.interactivity().is_some_and(|own| {
        let is_a_control = own.on_click.is_some() | own.focusable;
        is_a_control & own.aria.label.is_none()
    })
}

pub(crate) fn assert_controls_show_their_names(tree: &Node, styles: &Styles) {
    let mut unnamed = Vec::new();
    chain(tree, &mut |chain| {
        let control = chain.last().filter(|node| is_called_by_its_words(node));
        if control.is_some_and(|control| !shows_words(control, styles)) {
            let path = chain.iter().filter_map(|node| node.key());
            unnamed.push(path.collect::<Vec<_>>().join(" > "));
        }
        false
    });
    assert!(
        unnamed.is_empty(),
        "every word of a control is drawn `invisible()`, which leaves it no name for a screen reader: \
         give it an `aria_label` (README, \"A control is named from birth\"): {unnamed:#?}"
    );
}
