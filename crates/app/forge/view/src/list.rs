//! A list as one Tab stop, for either design: the arrows walk its rows
//! (the view's `list_cursor`), Enter or a click on a row its Items made
//! presses it, and a long list is virtual, painted a window at a time.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;

use view::prelude::*;
use view::{Div, ListAlignment, ListHorizontalSizingBehavior, ListState, Stateful};

use crate::{Forge, id};

/// Where the long lists whose rows are as tall as their words stand, each by its id.
#[derive(Default)]
pub(crate) struct Tall(RefCell<BTreeMap<&'static str, ListState>>);

impl Tall {
    pub(crate) fn rows(&self, id: &'static str, count: usize, at: usize) -> ListState {
        let mut held = self.0.borrow_mut();
        let rows = held.entry(id).or_insert_with(|| {
            let rows = ListState::new(count, ListAlignment::Top, px(0.));
            if at > 0 {
                rows.scroll_to_reveal_item(at);
            }
            rows
        });
        let stood = rows.item_count();
        let kept = stood.min(count);
        if stood != count {
            rows.splice(kept..stood, count - kept);
        }
        rows.clone()
    }

    pub(crate) fn reveals(&self, id: &str, row: usize) {
        if let Some(rows) = self.0.borrow().get(id) {
            rows.scroll_to_reveal_item(row);
        }
    }
}

pub(crate) fn cursor(forge: &Forge, id: &'static str) -> (usize, usize) {
    match forge.on_page.list_cursor {
        Some((list, row, cell)) if list == id => (row, cell),
        _ => match forge.on_page.stood {
            Some((list, row)) if list == id => (row, 0),
            _ => (0, 0),
        },
    }
}

pub(crate) fn walked(forge: &Forge, id: &'static str) -> bool {
    matches!(forge.on_page.list_cursor, Some((list, ..)) if list == id)
}

pub(crate) fn list(
    id_: &'static str,
    label: &str,
    count: usize,
    scroll: Option<&UniformListScrollHandle>,
    forge: &Forge,
    cx: &mut Context<Forge>,
    on_press: impl Fn(&mut Forge, usize, &mut Window, &mut Context<Forge>) + 'static,
) -> (Stateful<Div>, design::Items) {
    let (at, _) = cursor(forge, id_);
    let mut list = design::composite(id(id_), Role::ListBox, label.to_owned())
        .active(at.min(count.saturating_sub(1)), count);
    if let Some(scroll) = scroll {
        list = list.track_scroll(scroll);
    }
    let list = list
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.on_page.list_cursor = Some((id_, index, 0));
            forge.on_page.tall.reveals(id_, index);
            cx.notify();
        }))
        .on_press(
            cx.listener(move |forge, press: &design::Press, window, cx| {
                on_press(forge, press.index, window, cx)
            }),
        );
    let items = list.items();
    let list = list.build().flex_1().min_h(px(0.)).flex().flex_col();
    let list = match scroll {
        Some(_) => list,
        None => list.overflow_y_scroll(),
    };
    (list, items)
}

/// Rows as wide as the list or, where `widest` names one, as that row: the list then moves sideways
/// to its end.
pub(crate) fn window(
    element_id: &str,
    count: usize,
    widest: Option<usize>,
    scroll: Option<&UniformListScrollHandle>,
    paint: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
) -> AnyElement {
    let sideways = match widest {
        Some(_) => ListHorizontalSizingBehavior::Unconstrained,
        None => ListHorizontalSizingBehavior::FitList,
    };
    let mut list = uniform_list(id(element_id.to_owned()), count, paint)
        .with_width_from_item(widest)
        .with_horizontal_sizing_behavior(sideways);
    if let Some(scroll) = scroll {
        list = list.track_scroll(scroll);
    }
    list.flex_1().min_h(px(0.)).into_any_element()
}

/// A list of the lines of what `of` names. The app keeps where a list stands by its name and those
/// it is in, so another file's lines begin at their own start, down and sideways.
pub(crate) fn lines_of(of: &str, list: AnyElement, forge: &Forge) -> Stateful<Div> {
    div()
        .id(id(format!("forge-lines-of-{}/{of}", forge.repo_name())))
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(list)
}

/// How many columns `line` takes in the data face.
pub(crate) fn cells(line: &str) -> usize {
    line.chars()
        .map(|ch| match ch as u32 {
            0x1100..=0x115f
            | 0x2e80..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe30..=0xfe4f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300.. => 2,
            0x09 => 4,
            _ => 1,
        })
        .sum()
}
