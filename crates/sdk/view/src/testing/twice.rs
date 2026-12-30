//! Whether a title row under a finger draws the `···` that the phone draws itself at that row's end: two
//! of them side by side open two menus and say which is which to nobody.
use super::chain;
use crate::wire::{Node, SvgSource};

const MORE: &str = "icons/ellipsis.svg";

fn is_a_more(node: &Node) -> bool {
    matches!(node, Node::Svg { source: SvgSource::Asset(path), .. } if path == MORE)
}

fn is_a_title_row(node: &Node) -> bool {
    let own = node.interactivity();
    own.is_some_and(|own| own.title_row.is_some())
}

pub(crate) fn assert_one_more_in_a_title_row(tree: &Node) {
    let second = chain(tree, &mut |chain| {
        let more = chain.last().filter(|node| is_a_more(node));
        more.is_some_and(|_| chain.iter().any(|node| is_a_title_row(node)))
    });
    let path = second.map(|chain| {
        let path = chain.iter().filter_map(|node| node.key());
        path.collect::<Vec<_>>().join(" > ")
    });
    assert!(
        path.is_none(),
        "a phone draws a `···` of its own at the end of a title row, so what is done with the whole \
         page opens from its title, by `design::page(..).drops(..)`, and a control of the row draws \
         what is behind it: {path:?}"
    );
}
