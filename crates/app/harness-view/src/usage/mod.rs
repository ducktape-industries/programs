//! Selected-interval usage reads and retained controls shared by both agent layouts.
mod display;
mod report;
use crate::Agents;
use chrono::{Datelike, Duration, NaiveDate};
pub(crate) use display::render;
pub(crate) use report::{Group, Report};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use view::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Interval {
    pub from: u64,
    pub to: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct State {
    pub from: TextField,
    pub to: TextField,
    pub interval: Option<Interval>,
    pub group: Group,
    pub filter: Option<String>,
    pub offset: usize,
    pub group_offset: usize,
    pub open: BTreeSet<u64>,
    pub problem: Option<String>,
    #[serde(skip)]
    pub data: Reread<Report>,
}

fn date(millis: u64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(millis as i64)
        .unwrap_or_default()
        .date_naive()
}

fn millis(date: NaiveDate) -> Option<u64> {
    u64::try_from(date.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis()).ok()
}

pub(crate) fn week(now: u64) -> Option<Interval> {
    let day = date(now);
    let monday = day.checked_sub_signed(Duration::days(i64::from(
        day.weekday().num_days_from_monday(),
    )))?;
    Some(Interval {
        from: millis(monday)?,
        to: millis(monday.checked_add_signed(Duration::weeks(1))?)?,
    })
}

impl State {
    fn select(&mut self, interval: Interval) {
        self.interval = Some(interval);
        self.from
            .reset(date(interval.from).format("%Y-%m-%d").to_string());
        self.to
            .reset(date(interval.to).format("%Y-%m-%d").to_string());
        self.filter = None;
        self.offset = 0;
        self.group_offset = 0;
        self.open.clear();
        self.problem = None;
    }
}

async fn load(host: Host, agent: u64, interval: Interval) -> Result<Report, Error> {
    let mut report = Report::new(agent, interval);
    let mut page = harness::PageRequest::default();
    loop {
        let answer = host
            .query(harness::ask::Usage {
                agent,
                from: interval.from,
                to: interval.to,
                page,
            })
            .await?;
        report.history_complete = answer.history_complete;
        report.records.extend(answer.records.items);
        match answer.records.next {
            None => return Ok(report),
            next => {
                page = harness::PageRequest::resume(next, harness::PageRequest::default().limit())
            }
        }
    }
}

impl Agents {
    pub(crate) fn read_usage(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.screen.agent() else {
            return;
        };
        if self.usage.interval.is_none() {
            if self.now.get() == 0 {
                return;
            }
            let Some(interval) = week(self.now.get()) else {
                return;
            };
            self.usage.select(interval);
        }
        let Some(interval) = self.usage.interval else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.usage.data,
            move |_, cx| load(cx.host(), agent, interval),
            Self::read_usage,
        );
    }

    pub(crate) fn usage_week(&mut self, cx: &mut Context<Self>) {
        if let Some(interval) = week(self.now.get()) {
            self.usage.select(interval);
            self.read_usage(cx);
        }
        cx.notify();
    }

    pub(crate) fn usage_apply(&mut self, cx: &mut Context<Self>) {
        let parse = |text: String| {
            NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
                .ok()
                .and_then(millis)
        };
        let interval = parse(self.usage.from.text())
            .zip(parse(self.usage.to.text()))
            .filter(|(from, to)| from < to);
        match interval {
            Some((from, to)) => {
                self.usage.select(Interval { from, to });
                self.read_usage(cx);
            }
            None => {
                self.usage.problem = Some(
                    "Use YYYY-MM-DD dates, with End after Start. End is excluded; dates are UTC."
                        .into(),
                )
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
