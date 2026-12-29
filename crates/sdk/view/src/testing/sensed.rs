//! A sensor as tall as what it holds, holding what is as tall as the sensor, is told a height of
//! nothing by the app, whatever it was laid over. Found by the styles both declare, since the harness
//! lays nothing out and tells a sensor whatever a test says.
use gpui::{DefiniteLength, Length, StyleRefinement};

use super::chain;
use crate::wire::{Node, StyleId, Styles};

pub(crate) fn assert_sensors_have_a_height(tree: &Node, styles: &Styles) {
    let style = |id: Option<StyleId>| id.and_then(|id| styles.get(id));
    let mut flat = Vec::new();
    chain(tree, &mut |chain| {
        let Some(Node::Sensor {
            style: own, child, ..
        }) = chain.last()
        else {
            return false;
        };
        let fills = style(child.style()).is_some_and(is_a_part_of_what_holds_it);
        let is_flat = !style(Some(*own)).is_some_and(has_a_height);
        if fills & is_flat {
            let path = chain.iter().filter_map(|node| node.key());
            flat.push(path.collect::<Vec<_>>().join(" > "));
        }
        false
    });
    assert!(
        flat.is_empty(),
        "a sensor over something else has a height of its own, as `sensor(id, \
         div().size_full()).absolute().inset_0()` has, or it is told none (README, \
         \"What is gpui and what is ours\"): {flat:#?}"
    );
}

fn is_a_part_of_what_holds_it(style: &StyleRefinement) -> bool {
    matches!(
        style.size.height,
        Some(Length::Definite(DefiniteLength::Fraction(_)))
    )
}

fn has_a_height(style: &StyleRefinement) -> bool {
    let is_set = |length: &Option<Length>| matches!(length, Some(Length::Definite(_)));
    let is_pinned = is_set(&style.inset.top) & is_set(&style.inset.bottom);
    let grows = style.flex_grow.is_some_and(|grows| grows > 0.);
    let holds = is_set(&style.size.height) | is_set(&style.min_size.height);
    is_pinned | grows | holds | style.aspect_ratio.is_some()
}
