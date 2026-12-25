//! Whether the rows of a uniform list are as tall as each other: the host measures one and draws the rest at its
//! height, so words that may take a second line there lie over the next row (`crates/sdk/view/README.md`,
//! "In large letters").
use super::texts;
use crate::wire::{Node, Styles};

pub(crate) fn assert_rows_alike(tree: &Node, styles: &Styles) {
    let mut taller = Vec::new();
    collect_taller(tree, styles, false, &mut taller);
    assert!(
        taller.is_empty(),
        "the rows of a uniform_list are all as tall as one, so each of their words stands on one line: \
         `design::one_line`, never a caption, or a `list` (README, \"In large letters\"): {taller:#?}"
    );
}

fn collect_taller(node: &Node, styles: &Styles, in_a_row: bool, out: &mut Vec<String>) {
    let clamped = (node.style()).is_some_and(|style| styles[style].text.line_clamp.is_some());
    if in_a_row & clamped {
        out.extend(texts(Some(node)));
        return;
    }
    let in_a_row = in_a_row | matches!(node, Node::UniformList { .. });
    for child in node.children() {
        collect_taller(child, styles, in_a_row, out);
    }
}
