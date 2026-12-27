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
    let clock = design::clock(day.begins(hour));
    clock.replacen(":00", says!("", "시"), 1)
}

pub(crate) fn columns(view: &List, look: &Look, cx: &mut Context<List>) -> Div {
    let held = &view.finished;
    let counts = held.columns().into_iter().enumerate();
    let columns = counts.map(|(hour, count)| Column::counted(count, hour_clock(held, hour)));
    let columns: Vec<Column> = columns.collect();
    let shown = Day {
        id: "finished-hour",
        named: says!(
            "What was finished in the last 24 hours",
            "최근 24시간 동안 완료한 일"
        ),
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
        None => head(says!("Finished", "완료").to_owned(), None),
        Some(0) => head(
            says!(
                "Nothing finished in the last 24 hours",
                "최근 24시간 동안 완료한 일이 없습니다"
            )
            .to_owned(),
            None,
        ),
        Some(count) => {
            let said = says!(
                format!("{} finished", design::grouped(count as u64)),
                format!("완료 {}개", design::grouped(count as u64))
            );
            head(
                said,
                Some(says!("in the last 24 hours", "최근 24시간").to_owned()),
            )
        }
    }
}
