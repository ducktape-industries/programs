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

    /// A press that is one of a list's rows: not a tab, a link, a form's field, box or button, or
    /// what a finger slides (`design::slide_to`).
    fn picks(&self, node: &Node) -> bool {
        let Some(press) = node.interactivity().filter(|i| i.on_click.is_some()) else {
            return false;
        };
        let is_a_control = matches!(
            press.role,
            Some(Role::Tab | Role::Link | Role::CheckBox | Role::ComboBox)
        );
        let is_slid = press.pans.is_some();
        !is_a_control && !is_slid && !self.is_a_button(node)
    }

    /// A button stands its words in its middle, where a row begins them at its edge.
    fn is_a_button(&self, node: &Node) -> bool {
        let centres = (self.style(node)).is_some_and(|style| {
            is_a_line(style) && style.justify_content == Some(JustifyContent::Center)
        });
        centres || matches!(node.children(), [face] if self.is_a_button(face))
    }
}

fn is_a_line(style: &StyleRefinement) -> bool {
    let down = [FlexDirection::Column, FlexDirection::ColumnReverse];
    style.display == Some(Display::Flex)
        && !style.flex_direction.is_some_and(|way| down.contains(&way))
}

/// What one reads rather than picks from: a page's paper, a figure such as a chart, whose press points
/// at what it draws, and a message or a transcript's entry, which answers a press as a group or is
/// numbered among its set.
fn is_read(node: &Node) -> bool {
    node.interactivity().is_some_and(|read| {
        let is_a_group = read.role == Some(Role::Group) && read.on_click.is_some();
        let is_shown = matches!(read.role, Some(Role::Document | Role::Figure));
        is_shown || is_a_group || read.aria.position_in_set.is_some()
    })
}

fn holds_a_detent(node: &Node) -> bool {
    node.children()
        .iter()
        .any(|child| child.interactivity().is_some_and(|row| row.detent) || holds_a_detent(child))
}
