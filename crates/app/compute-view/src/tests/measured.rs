//! What is in use of a computer and what its runs used: against its owner's limit and without one, now and
//! as it went, and what of it a computer doesn't measure.
use compute::{ComputerUse, EndedRun, Outcome, RunUse};
use metrics_trait::{Query as Asks, Reply as Kept, SHORTEST_STEP as EVERY, Series};

use super::*;
use crate::went::Kind;

const GB: u64 = 1 << 30;
const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;
const LIMITS: Share = Share {
    cpu: Some(1_900),
    memory: Some(64 * GB),
    disk: None,
};

/// All there is of the computer, as it is set up.
const MOST: Share = Share {
    cpu: Some(3_200),
    memory: Some(100 * GB + GB / 5),
    disk: Some(900 * GB),
};

/// The key of the node beside `NODE`, which its figures go by.
const MEMBER: [u8; 32] = [7; 32];

/// What `NODE` uses while run 41 goes on there.
pub(super) fn in_use() -> ComputerUse {
    ComputerUse {
        node: NODE.to_vec(),
        computer: MEMBER.to_vec(),
        at: 99,
        cpus: Some(1_180),
        cpu_us: Some(90_000_000),
        memory: Some(152 * GB / 10),
        files_read: Some(31 * GB),
        disk: Some(148 * GB),
        disk_room: Some(52 * GB),
        runs: vec![Open::of(&RunUse {
            id: 41,
            cpus: Some(690),
            cpu_us: Some(60_000_000),
            memory: Some(98 * GB / 10),
            files_read: None,
        })],
    }
}

/// A run that had 11.2 CPUs at work for 18 minutes.
fn passed(id: u64) -> EndedRun {
    EndedRun {
        id,
        account: 21,
        label: Some("programs 7: gates".into()),
        toolchain: Some("rust-1.96.1".into()),
        keep: KEPT.into(),
        outcome: Outcome::Passed,
        ran_out_of_memory: false,
        assigned: 60,
        ended: 78,
        took_ms: Some(18 * MINUTE),
        cpu_us: Some(1_120 * 18 * MINUTE * 10),
        memory: Some(146 * GB / 10),
        memory_most: Some(20 * GB),
        others: Some(320),
        share: Some(Open::of(&LIMITS)),
    }
}

fn out_of_memory(id: u64) -> EndedRun {
    EndedRun {
        label: Some("app: ios".into()),
        outcome: Outcome::Errored,
        ran_out_of_memory: true,
        others: Some(0),
        share: Some(Open::of(&Share::default())),
        ..passed(id)
    }
}

fn answers(cx: &TestAppContext, used: Option<ComputerUse>, ended: Vec<EndedRun>) {
    cx.host()
        .handle::<Asked<compute::Compute>>(move |query| match query {
            Query::Uses { .. } => {
                let used = used.iter().map(Open::of);
                Ok(Reply::Uses(page(used.collect(), false)))
            }
            Query::EndedRuns { .. } => Ok(Reply::EndedRuns(ended.iter().map(Open::of).collect())),
            other => answer(other, false, true),
        });
}

/// `NODE` with what it uses and the runs that ended there, under its owner's limits.
pub(super) fn seen(share: Share, used: ComputerUse, touch: bool) -> TestAppContext {
    let mut cx = opened_with(false, true, touch);
    lent(&cx, Some(share), Some(MOST));
    answers(&cx, Some(used), vec![out_of_memory(40), passed(39)]);
    cx.host().stand::<compute::Compute>().moved();
    cx.host().stand::<halo_contract::Contract>().moved();
    if !touch {
        cx.simulate_resize(1100., 700.);
    }
    cx.run_until_parked();
    cx
}

pub(super) fn limited(touch: bool) -> TestAppContext {
    seen(LIMITS, in_use(), touch)
}

pub(super) fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

/// Whoever keeps figures kept `cpus`, in hundredths of a CPU, and as many readings of memory and disk.
pub(super) fn kept(cx: &TestAppContext, cpus: Vec<Option<u64>>) {
    cx.host().handle::<Asked<Metrics>>(move |asked| {
        let Asks::Lines { series, step, .. } = asked;
        let lines = series.into_iter().map(|series| {
            let read = |cpus: u64| match &*series.figure {
                "cpu-time" => cpus * step * 10,
                "memory-used" => cpus * GB / 100,
                _ => 148 * GB,
            };
            cpus.iter().map(|cpus| cpus.map(read)).collect()
        });
        Ok(Kept::Lines(lines.collect()))
    });
    cx.host().fills(metrics_trait::NAME, Some("acme/figures"));
}

/// Figures may have been read `times` more.
pub(super) fn read_on(cx: &mut TestAppContext, times: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW + times * EVERY,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn lines_asked(cx: &TestAppContext) -> Vec<Asks> {
    cx.host().requests::<Asked<Metrics>>()
}

#[test]
fn a_computer_shows_what_the_network_uses_of_what_its_owner_allows() {
    let cx = limited(false);
    let measured = format!(
        "What garage uses, of what its owner allows. Measured at {}.",
        came(99)
    );
    has(
        &cx,
        &[
            "1 running · 11.8 of 19 CPUs",
            "In use",
            &measured,
            "11.8 of 19",
            "15.2 of 64 GB",
            "148 GB",
            "31.0 GB more holds files it has read, and is given back when a build needs it.",
            "6.9",
            "9.8 GB",
        ],
    );
}

#[test]
fn a_computer_without_a_limit_shows_what_is_used_and_the_most_it_is_set_up_to_give() {
    let mut cx = seen(Share::default(), in_use(), false);
    let measured = format!(
        "What garage uses. Its owner set no limit, and as the computer is set up it can use up to 32 \
         CPUs, 100 GB of memory and 900 GB of disk. Measured at {}.",
        came(99)
    );
    has(
        &cx,
        &[
            "1 running · 11.8 CPUs",
            &measured,
            "11.8",
            "15.2 GB",
            "148 GB",
        ],
    );
    lent(&cx, Some(Share::default()), None);
    cx.host().stand::<halo_contract::Contract>().moved();
    cx.run_until_parked();
    let measured = format!(
        "What garage uses. Its owner set no limit. Measured at {}.",
        came(99)
    );
    has(&cx, &[&measured]);
}

#[test]
fn what_a_computer_does_not_measure_is_said_and_an_idle_one_uses_nothing() {
    let mac = ComputerUse {
        cpus: None,
        cpu_us: None,
        memory: None,
        files_read: None,
        runs: Vec::new(),
        ..in_use()
    };
    let cx = seen(Share::default(), mac, false);
    has(
        &cx,
        &[
            "148 GB",
            "Not measured on this computer: CPUs, Memory.",
            "1 running",
        ],
    );
    let idle = ComputerUse {
        cpus: None,
        memory: Some(0),
        runs: Vec::new(),
        ..in_use()
    };
    let cx = seen(LIMITS, idle, false);
    has(&cx, &["0.0 of 19", "0.0 of 64 GB"]);
    let cx = opened(false);
    has(&cx, &["Nothing was measured on this computer yet."]);
    lacks(&cx, &["Hour"]);
}

#[test]
fn the_use_of_a_computer_is_a_line_against_todays_limit_as_far_back_as_asked() {
    let mut cx = limited(false);
    lacks(&cx, &["Hour"]);
    kept(&cx, vec![Some(400), Some(1_900), None, Some(1_180)]);
    read_on(&mut cx, 1);
    let to = |step: u64| ((NOW + EVERY) / step + 1) * step;
    let from = to(EVERY) - 24 * HOUR;
    has(
        &cx,
        &[
            "Hour",
            "Day",
            "Week",
            "11.8 of 19",
            &format!("Most 19.0, {}", design::clock(from + EVERY)),
            "today's limit, 19",
            "today's limit, 64 GB",
            "20",
            "Where a line breaks, nothing was measured.",
        ],
    );
    let computer = abi::hex(&MEMBER);
    let asked = |whole: u64, step: u64| {
        let of = |figure: &str| Series {
            program: compute::PROGRAM.into(),
            figure: figure.into(),
            thing: computer.clone(),
        };
        let to = to(step);
        Asks::Lines {
            series: ["cpu-time", "memory-used", "disk-used"].map(of).into(),
            from: to - whole,
            to,
            step,
        }
    };
    assert_eq!(lines_asked(&cx).last(), Some(&asked(24 * HOUR, EVERY)));
    press(&mut cx, "used-reach-0");
    assert_eq!(lines_asked(&cx).last(), Some(&asked(HOUR, EVERY)));
    press(&mut cx, "used-reach-2");
    assert_eq!(lines_asked(&cx).last(), Some(&asked(7 * 24 * HOUR, HOUR)));
}

#[test]
fn a_line_ends_in_what_is_used_now_and_not_in_the_average_of_the_minutes_before() {
    let mut cx = limited(false);
    kept(&cx, vec![Some(400); 12]);
    read_on(&mut cx, 1);
    press(&mut cx, "used-reach-0");
    let now = design::clock(NOW + EVERY);
    has(&cx, &["11.8 of 19", &format!("Most 11.8, {now}")]);
    let whole = "Where a line breaks, nothing was measured.";
    lacks(&cx, &[whole]);
    kept(&cx, [vec![Some(400); 10], vec![None; 2]].concat());
    read_on(&mut cx, 2);
    let before = design::clock(NOW + EVERY);
    has(&cx, &[&format!("Most 11.8, {before}")]);
    lacks(&cx, &[whole]);
}

#[test]
fn a_line_that_is_whole_says_nothing_of_a_break_and_the_step_that_goes_on_is_none() {
    let mut cx = limited(false);
    kept(&cx, vec![Some(400), Some(0), None]);
    read_on(&mut cx, 1);
    has(&cx, &["today's limit, 19"]);
    lacks(&cx, &["Where a line breaks, nothing was measured."]);
}

#[test]
fn a_line_that_is_refused_says_why_beside_what_is_used_now() {
    let mut cx = limited(false);
    cx.host()
        .refuse::<Asked<Metrics>>("unavailable", "The node is away.");
    cx.host().fills(metrics_trait::NAME, Some("acme/figures"));
    read_on(&mut cx, 1);
    has(&cx, &["11.8 of 19", "The node is away."]);
    kept(&cx, vec![Some(400)]);
    press(&mut cx, "used-retry");
    lacks(&cx, &["The node is away."]);
    has(&cx, &["today's limit, 19"]);
}

#[test]
fn a_run_that_goes_on_says_what_it_uses_and_what_it_can() {
    let mut cx = limited(false);
    press(&mut cx, "run-41");
    has(
        &cx,
        &[
            "6.9 CPUs and 9.8 GB of memory",
            "what is free of 19 CPUs and 64 GB of memory",
            "attic",
        ],
    );
    let mut cx = seen(Share::default(), in_use(), false);
    press(&mut cx, "run-41");
    has(&cx, &["what is free of 32 CPUs and 100 GB of memory"]);
}

#[test]
fn a_run_that_ended_opens_with_what_it_used_and_what_it_had_it_from() {
    let mut cx = limited(false);
    has(&cx, &["Ended", "Passed", "Out of memory", "18 min", "11.2"]);
    press(&mut cx, "run-39");
    has(
        &cx,
        &[
            "Run 39",
            "programs 7: gates",
            "11.2 CPUs on average, 14.6 GB of memory at most",
            "3 h 21 min",
            "what is free of 19 CPUs and 64 GB of memory, shared with 3.2 other runs on average",
            KEPT,
        ],
    );
    lacks(&cx, &["Command", "Through"]);
    assert!(!cx.heard().iter().any(|words| words == "Run 39 ended."));
    press(&mut cx, "run-40");
    has(
        &cx,
        &[
            "Memory ran out on its computer and a part of the run was stopped. That says nothing \
             about the code.",
            "11.2 CPUs on average, 20.0 GB of memory at most",
            "what is free on the computer",
        ],
    );
}

#[test]
fn a_run_that_ends_while_it_is_open_says_how_and_keeps_what_it_was_asked() {
    let mut cx = limited(false);
    press(&mut cx, "run-41");
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| match query {
            Query::Handed { .. } => Ok(Reply::Handed(page(Vec::new(), false))),
            Query::Run { .. } => Ok(Reply::Run(None)),
            Query::Uses { .. } => Ok(Reply::Uses(page(Vec::new(), false))),
            Query::EndedRuns { .. } => Ok(Reply::EndedRuns(vec![Open::of(&passed(41))])),
            other => answer(other, false, true),
        });
    cx.host().stand::<compute::Compute>().moved();
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Run 41",
            "Passed",
            "11.2 CPUs on average, 14.6 GB of memory at most",
            "sh -c cargo test",
            "ducktape-industries/forge-ci",
        ],
    );
    assert!(cx.heard().iter().any(|words| words == "Run 41 ended."));
    press(&mut cx, "run-close");
    assert!(holds_the_keys(&cx, "run-41"), "its row, among those ended");
}

#[test]
fn a_phone_shows_the_same_and_every_page_fits() {
    let mut cx = limited(true);
    cx.simulate_resize(390., 844.);
    let fits = |cx: &TestAppContext| {
        let dense = cx.dense().to_vec();
        view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
    };
    has(&cx, &["1 running · 11.8 of 19 CPUs"]);
    let asked = lines_asked(&cx);
    read_on(&mut cx, 1);
    assert_eq!(lines_asked(&cx), asked, "no computer's page is open");
    press(&mut cx, &format!("offer-{SHORT}"));
    has(&cx, &["11.8 of 19", "6.9 CPUs · 9.8 GB", "Out of memory"]);
    fits(&cx);
    kept(&cx, vec![Some(400), None, Some(1_180)]);
    read_on(&mut cx, 2);
    has(&cx, &["today's limit, 19", "Week"]);
    fits(&cx);
    press(&mut cx, "run-40");
    has(&cx, &["app: ios", "Run 40"]);
    fits(&cx);
}

#[test]
fn a_chart_let_go_of_takes_back_no_other_charts_pick() {
    let mut charts = Charts::default();
    charts.pick(Kind::Cpus, Some(7));
    charts.pick(Kind::Memory, None);
    assert_eq!(charts.picked(Kind::Cpus), Some(7));
    charts.pick(Kind::Memory, Some(8));
    charts.pick(Kind::Cpus, None);
    assert_eq!(charts.picked(Kind::Memory), Some(8));
    assert_eq!(charts.picked(Kind::Cpus), None);
    charts.pick(Kind::Memory, None);
    assert_eq!(charts.picked(Kind::Memory), None);
}
