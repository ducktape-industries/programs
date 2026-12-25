//! Words that ask for a width beside others (`design::beside`, `design::room`) stand in a row: in a
//! column that width is a height, with a hole under the words. Found by the styles they declare, since
//! the harness lays nothing out.
use gpui::{FlexDirection, Length};

use super::{chain, texts};
use crate::design::WORDS_YIELD;
use crate::wire::{Node, StyleId, Styles};

pub(crate) fn assert_widths_stand_in_rows(tree: &Node, styles: &Styles) {
    let style = |id: Option<StyleId>| id.and_then(|id| styles.get(id));
    let is_a_column = |id: Option<StyleId>| {
        let way = style(id).and_then(|style| style.flex_direction);
        matches!(
            way,
            Some(FlexDirection::Column | FlexDirection::ColumnReverse)
        )
    };
    let asks_a_width = |id: Option<StyleId>| {
        style(id).is_some_and(|style| {
            let yields = style.flex_shrink == Some(WORDS_YIELD);
            yields & matches!(style.flex_basis, Some(Length::Definite(_)))
        })
    };
    let mut tall = Vec::new();
    chain(tree, &mut |chain| {
        let [.., above, words] = chain else {
            return false;
        };
        if is_a_column(above.style()) & asks_a_width(words.style()) {
            let path = chain.iter().filter_map(|node| node.key());
            let path = path.collect::<Vec<_>>().join(" > ");
            tall.push((path, texts(Some(*words))));
        }
        false
    });
    assert!(
        tall.is_empty(),
        "words made with `design::beside` or `design::room` stand in a column, where the width they \
         ask for is a height (README, \"In large letters\"): {tall:#?}"
    );
}
