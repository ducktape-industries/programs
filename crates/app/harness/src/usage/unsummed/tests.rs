use super::*;
use crate::usage::stats::DAY;
use crate::usage::stats::tests::{model, tool};
use crate::usage::{UsageKind, insert};
use crate::{PageRequest, UsageFacet, UsageFacets, UsageStat};
use program::{MockHost, Work};
use std::collections::BTreeMap;

const EVERY_KIND: [UsageFacets; 6] = [
    UsageFacets::Whole,
    UsageFacets::Models,
    UsageFacets::Tools,
    UsageFacets::Egress,
    UsageFacets::Reasons,
    UsageFacets::Conversations,
];

type Sums = BTreeMap<UsageFacet, UsageStat>;

fn read(ctx: &ExecCtx, (from, to): (u64, u64), facets: UsageFacets) -> Sums {
    let page = PageRequest::every();
    let read = stats::read(ctx, 21, from, to, facets, None, &page).unwrap();
    let rows = read.rows.items.into_iter();
    rows.map(|row| (row.facet, row.stat)).collect()
}

fn of_the_records(ctx: &ExecCtx, (from, to): (u64, u64), facets: UsageFacets) -> Sums {
    let hours = Range::new(RECORDS.key(&(21u64, from)), Some(RECORDS.key(&(21u64, to))));
    let mut sums = Sums::new();
    for (_, record) in RECORDS.scan(ctx, hours).unwrap() {
        for facet in UsageFacet::of(&record) {
            if facet.is_in(facets) {
                sums.entry(facet).or_default().add(&record);
            }
        }
    }
    sums
}

fn reads_as_its_records(ctx: &ExecCtx, when: &str) {
    for hours in [(0, 3 * DAY), (DAY - HOUR, DAY + HOUR), (DAY, 2 * DAY)] {
        for facets in EVERY_KIND {
            assert_eq!(
                read(ctx, hours, facets),
                of_the_records(ctx, hours, facets),
                "{facets:?} of {hours:?} {when}"
            );
        }
    }
}

fn kept(ctx: &ExecCtx, record: UsageRecord) -> UsageRecord {
    let key = insert(ctx, record).unwrap();
    RECORDS.get(ctx, &key).unwrap().unwrap()
}

fn finished(ctx: &ExecCtx, before: &UsageRecord, failed: bool) {
    let UsageKind::Tool { id, name, .. } = before.kind.clone() else {
        panic!("only a tool's run finishes after it is saved");
    };
    let after = UsageRecord {
        finished: Some(before.time + 40_000),
        kind: UsageKind::Tool {
            id,
            name,
            failed: Some(failed),
        },
        ..before.clone()
    };
    let key = (after.agent, after.time, after.conversation, after.event);
    RECORDS.put(ctx, &key, &after);
    stats::changed(ctx, before, &after).unwrap();
}

fn work_of(host: &MockHost, act: impl FnOnce()) -> (u64, u64) {
    host.borrow_mut().work = Work::default();
    act();
    let done = host.borrow();
    (done.work.sets, done.work.deletes)
}

#[test]
fn a_read_adds_what_waits_so_it_says_what_the_records_do_at_every_step() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let mut running = Vec::new();
    for step in 0..600 {
        let now = DAY - HOUR + step * 15_000;
        let conversation = step % 4;
        match step % 3 {
            0 => {
                kept(&ctx, model(21, conversation, now, step, Some(step)));
            }
            1 => running.push(kept(&ctx, tool(now, None, None))),
            _ => {
                let of_an_older_frame = now - step % 7 * 600_000;
                kept(&ctx, model(21, conversation, of_an_older_frame, step, None));
            }
        }
        if step % 30 == 29 {
            for run in running.drain(..running.len() / 2) {
                finished(&ctx, &run, run.event % 2 == 0);
            }
        }
        if step % 37 == 0 {
            reads_as_its_records(&ctx, &format!("after {step} records"));
        }
    }
    reads_as_its_records(&ctx, "at the end");
}

#[test]
fn a_saved_record_writes_one_row_and_many_write_each_sum_once() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let saved_at = |second: u64| {
        let record = UsageRecord {
            event: second,
            ..model(21, 7, HOUR + second * 1_000, 10, Some(900))
        };
        let key = (record.agent, record.time, record.conversation, record.event);
        RECORDS.put(&ctx, &key, &record);
        work_of(&host, || stats::saved(&ctx, &record).unwrap())
    };
    let (sums, waiting) = (6, 1);
    saved_at(1);
    for second in 2..=SUMMED_AT_ONCE {
        assert_eq!(saved_at(second), (waiting, 0), "the record of {second}");
    }
    assert_eq!(saved_at(SUMMED_AT_ONCE + 1), (sums, waiting));
    assert_eq!(saved_at(SUMMED_AT_ONCE + 2), (waiting, 0));
    reads_as_its_records(&ctx, "after more than are summed at once");
}

#[test]
fn a_run_that_ends_while_it_waits_moves_no_sum_and_one_already_summed_moves_its_own() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    let summed = kept(&ctx, tool(DAY, None, None));
    let waiting = kept(&ctx, tool(DAY + 1, None, None));
    let written = |run: &UsageRecord| {
        let (sets, _) = work_of(&host, || finished(&ctx, run, false));
        sets - 1
    };
    assert_eq!(written(&waiting), 0);
    assert_eq!(written(&summed), 6, "an hour and a day of three facets");
    reads_as_its_records(&ctx, "after both ended");
}

#[test]
fn an_hour_is_summed_once_a_later_one_begins_so_a_read_of_it_meets_no_newer_record() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for minute in [1, 2, 3, 61] {
        kept(&ctx, model(21, 7, DAY + minute * 60_000, 10, None));
    }
    let hours: Vec<AgentHour> = (UNSUMMED.all(&ctx).unwrap().into_iter())
        .map(|(hour, _)| hour)
        .collect();
    assert_eq!(hours, [(21, DAY + HOUR)]);
    assert!(between(&ctx, 21, DAY, DAY + HOUR).unwrap().is_empty());
    reads_as_its_records(&ctx, "with one hour over");
}

#[test]
fn what_older_code_summed_after_the_records_that_wait_is_not_summed_again() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env(crate::PROGRAM));
    for second in 0..4 {
        kept(&ctx, model(21, 7, DAY + second, 10, None));
        kept(&ctx, model(21, 8, DAY + HOUR + second, 10, None));
    }
    let by_older_code = UsageRecord {
        event: 90,
        ..model(21, 7, DAY + HOUR + 60_000, 10, None)
    };
    RECORDS.put(&ctx, &(21, by_older_code.time, 7, 90), &by_older_code);
    stats::add(&ctx, &[by_older_code]).unwrap();
    let mut after = None;
    loop {
        after = sum_page(&ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert!(UNSUMMED.all(&ctx).unwrap().is_empty());
    reads_as_its_records(&ctx, "once the walk is over");
}
