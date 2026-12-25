//! What came of the last day as a column an hour, which a hand slides over: the hour under it is told
//! below the columns, and the view that keeps them shows what was finished in it.
use view::design::{Hand, HandOver, rem};
use view::prelude::*;
use view::{Div, FontWeight, relative};

use crate::lists::Look;

const TALL: f64 = 72.;
const LOW: f64 = 3.;
const LABEL: f64 = 160.;
const CLOCKS_AT_REST: usize = 4;
const CLOCKS_FROM_THE_EDGE: usize = 1;

/// The day as it is drawn: how many came of each hour, the oldest first, and the clock each began at.
pub struct Day<'a> {
    pub id: &'static str,
    pub named: &'static str,
    pub counts: &'a [usize],
    pub clocks: &'a [String],
    pub told: Option<usize>,
    pub hand: &'a HandOver,
}

fn marks(hours: usize) -> Vec<usize> {
    let last = hours.saturating_sub(1 + CLOCKS_FROM_THE_EDGE);
    let between = last.saturating_sub(CLOCKS_FROM_THE_EDGE) / (CLOCKS_AT_REST - 1);
    (0..CLOCKS_AT_REST)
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
    let hours = day.counts.len();
    let most = day.counts.iter().copied().max().unwrap_or_default().max(1);
    let heard = cx.listener(move |view: &mut V, hand: &Hand, _, cx| on_hand(view, *hand, cx));
    let mut strip = design::under_hand(day.id, day.named, day.hand, ladder, theme, heard)
        .gap(rem(3.))
        .at(day.told);
    for (hour, (count, clock)) in day.counts.iter().zip(day.clocks).enumerate() {
        let is_told = day.told == Some(hour);
        let is_lit = is_told || day.told.is_none();
        let colour = match (count, is_lit) {
            (0, _) => theme.border_strong,
            (_, true) => theme.success,
            (_, false) => theme.success_soft,
        };
        let high = (TALL * *count as f64 / most as f64).max(LOW);
        let column = div()
            .id("column")
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .h(rem(high))
            .bg(colour)
            .motion(design::changes());
        let column = div().relative().w_full().h(rem(TALL)).child(column);
        strip = strip.place(
            format!("{}-{hour}", day.id),
            format!("{count} at {clock}"),
            column,
        );
    }
    let told = (day.told).and_then(|hour| Some((hour, day.counts.get(hour)?, &day.clocks[hour])));
    let under = match told {
        Some((hour, count, clock)) => {
            let said = match count {
                0 => format!("Nothing at {clock}"),
                _ => format!("{count} at {clock}"),
            };
            let within_the_edges = hour.max(2).min(hours.saturating_sub(3));
            let said = label(within_the_edges, hours, said, theme.success);
            vec![said.font_weight(FontWeight::MEDIUM)]
        }
        None => (marks(hours).into_iter())
            .map(|hour| label(hour, hours, day.clocks[hour].clone(), theme.faint))
            .collect(),
    };
    let under = div()
        .relative()
        .h(rem(24.))
        .pt(rem(4.))
        .text_type(sizes.small)
        .children(under);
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
    fn four_clocks_stand_under_a_day_as_far_from_one_edge_as_from_the_other() {
        assert_eq!(marks(24), [1, 8, 15, 22]);
        assert!(marks(0).is_empty());
    }
}
