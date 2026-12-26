//! The lists of the board, its objects, its changes and the boards themselves: one Tab stop each,
//! whose rows the arrows walk, and the row that holds what each shows.
use super::*;
use design::{Presses, Rows, Stand};
use view::{Stateful, UniformListScrollHandle};

type Taken = fn(&mut Sketches, u64, Cx);

/// Where a person on the keys stands in one of the lists, and what a press on its row does.
pub(crate) struct Walk {
    stand: Stand,
    of: fn(&mut Walks) -> &mut Walk,
    takes: Taken,
    pub(super) scroll: UniformListScrollHandle,
}

pub(crate) struct Walks {
    pub(super) objects: Walk,
    pub(super) changes: Walk,
    pub(super) boards: Walk,
}

impl Walk {
    fn new(of: fn(&mut Walks) -> &mut Walk, takes: Taken) -> Self {
        Self {
            stand: Stand::default(),
            of,
            takes,
            scroll: UniformListScrollHandle::default(),
        }
    }

    pub(super) fn stand(&self) -> Stand {
        self.stand.clone()
    }
}

impl Default for Walks {
    fn default() -> Self {
        Self {
            objects: Walk::new(|walks| &mut walks.objects, Sketches::picks),
            changes: Walk::new(|walks| &mut walks.changes, Sketches::locate),
            boards: Walk::new(
                |walks| &mut walks.boards,
                |v, n, cx| {
                    let route = Route {
                        board: Some(n),
                        change: None,
                    };
                    v.open(route, cx)
                },
            ),
        }
    }
}

impl Kit {
    pub(super) fn walked(
        &self,
        (id, name): (&'static str, &'static str),
        walk: &Walk,
        numbers: &[u64],
        cx: Cx,
    ) -> (Stateful<Div>, Rows) {
        let (of, takes) = (walk.of, walk.takes);
        let held = numbers.iter().map(|&n| {
            let press = cx.listener(move |v: &mut Sketches, pressed: &ClickEvent, w, cx| {
                v.presses(pressed, w, cx, |v, cx| takes(v, n, cx))
            });
            Presses::of(n.to_string()).press(press)
        });
        let held: Vec<_> = held.collect();
        let stands = cx.processor(move |v: &mut Sketches, stand: Stand, _, cx| {
            let walk = of(&mut v.walks);
            if stand.is_by_keys() {
                (walk.scroll).scroll_to_item(stand.at(), view::ScrollStrategy::Nearest);
            }
            walk.stand = stand;
            cx.notify();
        });
        design::rows(id, name, &walk.stand, held, stands)
    }

    pub(super) fn line(
        &self,
        made: &Rows,
        at: usize,
        id: String,
        said: String,
        holds: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    ) -> Stateful<Div> {
        let hovered = self.t.surface;
        let row = div().id(format!("line-{id}")).flex().flex_col();
        let shown = design::row(id, &self.l, &self.t)
            .cursor_pointer()
            .hover(move |style| style.bg(hovered))
            .when(made.is_lit(at), |shown| shown.bg(hovered))
            .aria_label(said.clone());
        let shown = design::pressed(holds(shown), &self.l);
        made.row(at, said, row.child(made.press(at, 0, shown, Role::Button)))
    }

    pub(super) fn named(&self, name: String) -> Div {
        design::row_words(design::row_title(name, &self.l, &self.t))
    }

    pub(super) fn whole(&self, words: String) -> Div {
        let words = div().text_color(self.t.foreground).child(words);
        design::row_words(words.text_type(self.l.body))
    }
}
