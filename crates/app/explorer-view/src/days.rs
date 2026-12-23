//! What the account on screen did day by day, on the reader's own midnights: a year read once as
//! its page opens, and the days it acts on now standing over it (activity's `Days`).
use std::collections::BTreeMap;

use abi::open::Open;
use activity_contract::Day;
use view::prelude::*;

use crate::{Explorer, Route, queries};

pub(crate) const HOUR: u64 = 3_600_000;
pub(crate) const DAY: u64 = 24 * HOUR;
pub(crate) const WEEKS: u64 = 53;

const A_YEAR: u64 = WEEKS * 7 + 1;
const TODAY_AND_THE_DAY_IT_BEGAN_ON: u64 = 2;

#[derive(Default)]
pub(crate) struct Days {
    account: Option<u64>,
    reading: Option<Task<()>>,
    newest: Reread<Vec<Day>>,
    told: BTreeMap<u64, [u32; 24]>,
    frames: BTreeMap<u64, u64>,
    midnight: u64,
    is_whole: bool,
    pub(crate) today: design::Moves<u64, u64>,
}

impl Days {
    pub(crate) fn of(&self, account: u64) -> Option<&Self> {
        let is_drawn = self.account == Some(account) && self.is_whole && !self.frames.is_empty();
        is_drawn.then_some(self)
    }

    pub(crate) fn on(&self, day: u64) -> u64 {
        self.frames.get(&day).copied().unwrap_or(0)
    }

    pub(crate) fn since(&self, day: u64) -> u64 {
        self.frames.range(day..).map(|(_, frames)| frames).sum()
    }

    pub(crate) fn keep_midnights(&mut self) {
        let midnight = design::local(DAY);
        if std::mem::replace(&mut self.midnight, midnight) == midnight {
            return;
        }
        self.frames.clear();
        let told = std::mem::take(&mut self.told).into_iter();
        self.take(told.map(|(day, hours)| Day { day, hours }).collect());
    }

    fn is_unread(&self) -> bool {
        !self.is_whole && self.reading.is_none()
    }

    fn joins(&self, newest: &[Day]) -> bool {
        let last_held = self.told.last_key_value().map(|(day, _)| *day);
        let first_told = newest.last().map(|told| told.day);
        let a_day_is_missing = (first_told.zip(last_held)).is_some_and(|(told, held)| told > held);
        !a_day_is_missing
    }

    fn take(&mut self, days: Vec<Day>) {
        self.keep_midnights();
        for Day { day, hours } in days {
            let told = self.told.entry(day).or_insert([0; 24]);
            for (hour, (frames, told)) in (0..).zip(hours.into_iter().zip(told)) {
                let more = frames.saturating_sub(*told);
                if more == 0 {
                    continue;
                }
                *told = frames;
                let on = design::local(day * DAY + hour * HOUR) / DAY;
                *self.frames.entry(on).or_insert(0) += u64::from(more);
            }
        }
    }
}

fn known(days: Vec<Open<Day>>) -> Vec<Day> {
    days.iter().filter_map(Open::read).collect()
}

impl Explorer {
    pub(crate) fn read_days(&mut self, cx: &mut Context<Self>) {
        let account = match self.pages.top() {
            Route::Account(number) => Some(*number),
            _ => None,
        };
        let is_asked = self.days.account == account && !self.days.is_unread();
        if is_asked {
            return;
        }
        self.days = Days {
            account,
            ..Days::default()
        };
        let Some(number) = account else {
            return;
        };
        self.read_year(number, cx);
        cx.stand(
            self,
            |view| &mut view.days.newest,
            queries::newest_days(number, TODAY_AND_THE_DAY_IT_BEGAN_ON),
            |newest| known(newest.items),
            move |view, cx| view.newest_days_told(number, cx),
        );
    }

    fn read_year(&mut self, number: u64, cx: &mut Context<Self>) {
        let year = cx.host().query(queries::newest_days(number, A_YEAR));
        self.days.reading = Some(cx.land(year, |view, year, cx| {
            view.days.reading = None;
            match year {
                Ok(year) => {
                    view.days.take(known(year.items));
                    let told_meanwhile = view.days.newest.ready().cloned();
                    view.days.take(told_meanwhile.unwrap_or_default());
                    view.days.is_whole = true;
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("an account's days", &refusal),
            }
        }));
    }

    fn newest_days_told(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(newest) = self.days.newest.ready().cloned() else {
            return;
        };
        let follows = self.days.is_whole && self.days.joins(&newest);
        if follows {
            self.days.take(newest);
        } else if self.days.reading.is_none() {
            self.read_year(number, cx);
        }
    }
}
