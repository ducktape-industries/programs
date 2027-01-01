//! Whether a finger feels a list pass: every row it could pick from, in what scrolls under it, is a detent
//! (`crates/sdk/view/README.md`, "What is felt"). Rows are found by their declared styles, since the
//! harness lays nothing out.
use crate::wire::{Node, Styles};
use crate::{Role, StyleRefinement};
use gpui::{
    AlignItems, DefiniteLength, Display, FlexDirection, JustifyContent, Length, Overflow, Position,
};

struct Looked<'a> {
    styles: &'a Styles,
    silent: Vec<String>,
}

#[derive(Clone, Copy)]
struct Within {
    scroller: bool,
    wide: bool,
}

pub(crate) fn assert_rows_tick(tree: &Node, styles: &Styles) {
    let silent = silent_rows(tree, styles);
    assert!(
        silent.is_empty(),
        "a finger feels every row it could pick from as it passes: build the row on `design::row`, or \
         finish it with `design::pressed_row` (README, \"What is felt\"): {silent:#?}"
    );
}

/// The rows of `tree` that a finger scrolls past in silence, by their key paths.
fn silent_rows(tree: &Node, styles: &Styles) -> Vec<String> {
    let mut looked = Looked {
        styles,
        silent: Vec::new(),
    };
    let top = Within {
        scroller: false,
        wide: true,
    };
    looked.walk(tree, None, top, &mut Vec::new());
    looked.silent
}

impl Looked<'_> {
    fn style(&self, node: &Node) -> Option<&StyleRefinement> {
        self.styles.get(node.style()?)
    }

    fn walk(&mut self, node: &Node, parent: Option<&Node>, within: Within, path: &mut Vec<String>) {
        if is_read(node) || node.interactivity().is_some_and(|row| row.detent) {
            return;
        }
        let scrolls = matches!(node, Node::List { .. } | Node::UniformList { .. })
            || (self.style(node)).is_some_and(|style| style.overflow.y == Some(Overflow::Scroll));
        let wide = within.wide && self.is_as_wide(node, parent);
        let named = node.key().map(str::to_owned);
        path.extend(named.clone());
        if within.scroller && wide && !scrolls && self.picks(node) && !holds_a_detent(node) {
            self.silent.push(path.join(" > "));
        }
        let inside = Within {
            scroller: within.scroller || scrolls,
            wide: wide || scrolls,
        };
        for child in node.children() {
            self.walk(child, Some(node), inside, path);
        }
        if named.is_some() {
            path.pop();
        }
    }

    fn is_as_wide(&self, node: &Node, parent: Option<&Node>) -> bool {
        let whole = Length::Definite(DefiniteLength::Fraction(1.));
        let own = self.style(node);
        if own.is_some_and(|style| style.position == Some(Position::Absolute)) {
            return own
                .is_some_and(|style| style.inset.left.is_some() && style.inset.right.is_some());
        }
        match own.and_then(|style| style.size.width) {
            Some(width) if width == whole => return true,
            Some(Length::Definite(_)) => return false,
            _ => {}
        }
        let Some(parent) = parent else { return true };
        if matches!(parent, Node::List { .. } | Node::UniformList { .. }) {
            return true;
        }
        let above = self.style(parent);
        let in_a_line = above.is_some_and(is_a_line);
        let grows = |node: &Node| {
            (self.style(node)).is_some_and(|style| style.flex_grow.is_some_and(|share| share > 0.))
        };
        if in_a_line {
            let growing = parent
                .children()
                .iter()
                .filter(|child| grows(child))
                .count();
            return grows(node) && growing == 1;
        }
        let held_narrow = |align: Option<AlignItems>| {
            matches!(
                align,
                Some(
                    AlignItems::Start
                        | AlignItems::End
                        | AlignItems::FlexStart
                        | AlignItems::FlexEnd
                        | AlignItems::Center
                )
            )
        };
        let own_place = own.and_then(|style| style.align_self);
        !held_narrow(own_place.or(above.and_then(|style| style.align_items)))
    }

    fn picks(&self, node: &Node) -> bool {
        let Some(press) = node.interactivity().filter(|i| i.on_click.is_some()) else {
            return false;
        };
        let is_a_control = matches!(
            press.role,
            Some(Role::Tab | Role::Link | Role::CheckBox | Role::ComboBox)
        );
        let is_slid = press.pans.is_some();
        let is_played =
            (press.consumes_keys.iter()).any(|key| !matches!(key.as_ref(), "enter" | "space"));
        !is_a_control && !is_slid && !is_played && !self.is_a_button(node)
    }

    /// A button centres its words or, when flush, pulls its press box past the paragraph edge.
    fn is_a_button(&self, node: &Node) -> bool {
        let left = self.style(node).and_then(|style| style.margin.left);
        let flush = super::drawn_px(left).is_some_and(|left| left < 0.);
        flush || self.centres_words(node)
    }

    fn centres_words(&self, node: &Node) -> bool {
        let centres = (self.style(node)).is_some_and(|style| {
            is_a_line(style) && style.justify_content == Some(JustifyContent::Center)
        });
        centres || matches!(node.children(), [face] if self.centres_words(face))
    }
}

fn is_a_line(style: &StyleRefinement) -> bool {
    let down = [FlexDirection::Column, FlexDirection::ColumnReverse];
    style.display == Some(Display::Flex)
        && !style.flex_direction.is_some_and(|way| down.contains(&way))
}

/// What one reads rather than picks from, by the kit's own judgement, and a group that answers a press
/// or a hold, such as a transcript's entry.
fn is_read(node: &Node) -> bool {
    node.interactivity().is_some_and(|read| {
        let answers = read.on_click.is_some() || read.on_aux_click.is_some();
        let is_a_group = read.role == Some(Role::Group) && answers;
        is_a_group || crate::interactivity::is_read(read.role)
    })
}

fn holds_a_detent(node: &Node) -> bool {
    node.children()
        .iter()
        .any(|child| child.interactivity().is_some_and(|row| row.detent) || holds_a_detent(child))
}
