//! An amount an hour or a day as a column each, which a hand slides over: the one under it is told
//! below them, and the view that keeps them shows what stands behind it.
use view::design::{Hand, HandOver, rem};
use view::prelude::*;
use view::{Div, FontWeight, relative};

use crate::lists::Look;

const LOW: f64 = 3.;
const OVER_IT: f64 = 18.;
const LABEL: f64 = 160.;
const CLOCKS_AT_REST: usize = 4;
const CLOCKS_IN_LARGE_LETTERS: usize = 2;
const CLOCKS_FROM_THE_EDGE: usize = 1;

/// One column: how much it stands for, what is told of it under a hand, and the name it goes by.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub much: u64,
    pub said: String,
    pub name: String,
    /// Its amount, over it at all times: then every column has its name under it too. In large letters
    /// neither has the room, and it is told under a hand as an hour's is.
    pub amount: Option<String>,
}

impl Column {
    /// So many things in the hour that began at `clock`.
    pub fn counted(count: usize, clock: String) -> Column {
        let said = match count {
            0 => says!(format!("Nothing at {clock}"), format!("{clock}에는 없음")),
            _ => says!(
                format!("{count} at {clock}"),
                format!("{clock}에 {count}개")
            ),
        };
        Column {
            much: count as u64,
            said,
            name: clock,
            amount: None,
        }
    }
}

/// The columns as they are drawn, the oldest first.
pub struct Day<'a> {
    pub id: &'static str,
    pub named: &'static str,
    pub columns: &'a [Column],
    pub told: Option<usize>,
    pub hand: &'a HandOver,
    /// What a column is drawn in, and one that another is told beside.
    pub ink: (Hsla, Hsla),
    pub tall: f64,
    pub apart: f64,
}

fn marks(hours: usize, clocks: usize) -> Vec<usize> {
    let last = hours.saturating_sub(1 + CLOCKS_FROM_THE_EDGE);
    let between = last.saturating_sub(CLOCKS_FROM_THE_EDGE) / (clocks - 1);
    (0..clocks)
        .map(|mark| CLOCKS_FROM_THE_EDGE + mark * between.max(1))
        .filter(|hour| *hour < hours)
        .collect()
}

fn label(hour: usize, hours: usize, said: String, ink: Hsla) -> Div {
    let middle = (hour as f32 + 0.5) / hours as f32;
    div()
        .absolute()
        .top_0()
        .left(relative(middle))
        .ml(rem(-LABEL / 2.))
        .w(rem(LABEL))
        .flex()
        .justify_center()
        .whitespace_nowrap()
        .text_color(ink)
        .child(said)
}

impl Day<'_> {
    fn is_lit(&self, at: usize) -> bool {
        self.told.is_none_or(|told| told == at)
    }

    fn drawn(&self, at: usize, most: u64, look: &Look) -> Div {
        let column = &self.columns[at];
        let (ink, soft) = self.ink;
        let colour = match (column.much, self.is_lit(at)) {
            (0, _) => look.theme.border_strong,
            (_, true) => ink,
            (_, false) => soft,
        };
        let high = (self.tall * column.much as f64 / most as f64).max(LOW);
        let stands = div()
            .id("column")
            .w_full()
            .flex_none()
            .h(rem(high))
            .bg(colour)
            .motion(design::changes());
        let amount = column.amount.clone().filter(|_| !look.ladder.narrow);
        let amount = amount.map(|amount| {
            let ink = match self.is_lit(at) {
                true => look.theme.foreground,
                false => look.theme.muted,
            };
            div()
                .flex_none()
                .h(rem(OVER_IT))
                .whitespace_nowrap()
                .text_type(look.sizes.small)
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink)
                .child(amount)
        });
        let over = match amount {
            Some(_) => OVER_IT,
            None => 0.,
        };
        div()
            .w_full()
            .h(rem(self.tall + over))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .children(amount)
            .child(stands)
    }

    fn names(&self, look: &Look) -> Vec<Div> {
        let count = self.columns.len();
        let has_amounts = self.columns.iter().any(|column| column.amount.is_some());
        let (is_each_named, clocks) = match look.ladder.narrow {
            true => (false, CLOCKS_IN_LARGE_LETTERS),
            false => (has_amounts, CLOCKS_AT_REST),
        };
        let name = |at: usize, ink| label(at, count, self.columns[at].name.clone(), ink);
        if is_each_named {
            let named = (0..count).map(|at| match self.told == Some(at) {
                true => name(at, self.ink.0).font_weight(FontWeight::MEDIUM),
                false => name(at, look.theme.muted),
            });
            return named.collect();
        }
        match self.told.filter(|at| *at < count) {
            Some(at) if look.ladder.narrow => {
                let said = div()
                    .text_color(self.ink.0)
                    .child(self.columns[at].said.clone());
                vec![said.font_weight(FontWeight::MEDIUM)]
            }
            Some(at) => {
                let within_the_edges = at.max(2).min(count.saturating_sub(3));
                let said = self.columns[at].said.clone();
                let said = label(within_the_edges, count, said, self.ink.0);
                vec![said.font_weight(FontWeight::MEDIUM)]
            }
            None => (marks(count, clocks).into_iter())
                .map(|at| name(at, look.theme.muted))
                .collect(),
        }
    }
}

pub fn day<V: 'static>(
    day: &Day<'_>,
    on_hand: fn(&mut V, Hand, &mut Context<V>),
    look: &Look,
    cx: &mut Context<V>,
) -> Div {
    let Look {
        sizes,
        ladder,
        theme,
    } = look;
    let most = day.columns.iter().map(|column| column.much).max();
    let most = most.unwrap_or_default().max(1);
    let heard = cx.listener(move |view: &mut V, hand: &Hand, _, cx| on_hand(view, *hand, cx));
    let mut strip = design::under_hand(day.id, day.named, day.hand, ladder, theme, heard)
        .gap(rem(day.apart))
        .at(day.told);
    for (at, column) in day.columns.iter().enumerate() {
        strip = strip.place(
            format!("{}-{at}", day.id),
            column.said.clone(),
            day.drawn(at, most, look),
        );
    }
    let under = div()
        .relative()
        .min_h(rem(24.))
        .pt(rem(4.))
        .text_type(sizes.small)
        .children(day.names(look));
    div()
        .flex()
        .flex_col()
        .px(rem(sizes.side))
        .child(strip)
        .child(under)
}

#[cfg(test)]
mod tests {
    use super::marks;

    #[test]
    fn the_clocks_stand_under_a_day_as_far_from_one_edge_as_from_the_other() {
        assert_eq!(marks(24, 4), [1, 8, 15, 22]);
        assert_eq!(marks(24, 2), [1, 22]);
        assert!(marks(0, 4).is_empty());
    }
}
