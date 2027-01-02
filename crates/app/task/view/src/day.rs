//! What was finished in the last day as the list shows it: the columns a hand slides over, and the tasks
//! finished in the hour it tells with what came of each.
use view::design::rem;
use view::prelude::*;
use view::{Div, Rems, Stateful};
use working_view::day::{Column, Day, day};
use working_view::lists::{Look, Sizes, section_head};

use crate::finished::Finished;
use crate::list::List;

const LEAST_ROW: f64 = 40.;

pub(crate) fn room_under(rows: usize, sizes: &Sizes) -> Rems {
    let every = match sizes.touch {
        true => 560.,
        false => 440.,
    };
    rem((every - LEAST_ROW * rows as f64).max(0.))
}

fn hour_clock(day: &Finished, hour: usize) -> String {
    design::hour(day.begins(hour))
}

pub(crate) fn columns(view: &List, look: &Look, cx: &mut Context<List>) -> Div {
    let held = &view.finished;
    let counts = held.columns().into_iter().enumerate();
    let columns = counts.map(|(hour, count)| Column::counted(count, hour_clock(held, hour)));
    let columns: Vec<Column> = columns.collect();
    let shown = Day {
        id: "finished-hour",
        named: say!(what_was_finished_in_last),
        columns: &columns,
        told: held.told(),
        hand: &held.hand,
        ink: (look.theme.success, look.theme.success_soft),
        tall: 72.,
        apart: 3.,
    };
    day(&shown, List::hand_on_the_day, look, cx)
}

pub(crate) fn head(view: &List, look: &Look) -> Stateful<Div> {
    let day = &view.finished;
    let head = |said: String, more| section_head("finished", said, more, look);
    match day.count() {
        None => head(say!(finished).to_owned(), None),
        Some(0) => head(say!(nothing_finished_in_last_24).to_owned(), None),
        Some(count) => {
            let said = say!(count_finished, count);
            head(said, Some(say!(in_last_24_hours).to_owned()))
        }
    }
}
