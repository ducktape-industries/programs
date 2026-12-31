//! The logs a computer keeps of its programs, on its owner's page: who reads them from elsewhere, the press that
//! takes that back, and the one that has it keep those it keeps none of yet.
use halo_contract::LogReader;

use super::*;

const SAID_YES: u64 = 1_798_632_000_000;

fn reads(account: u64) -> LogReader {
    LogReader {
        account,
        since_ms: SAID_YES,
    }
}

pub(super) fn keeps() -> Logs {
    Logs {
        programs: vec![SHELL.into()],
        readers: vec![reads(20), reads(30)],
        asks_each_time: false,
        asks: Vec::new(),
        answers: true,
    }
}

pub(super) fn opened(logs: Logs) -> (TestAppContext, Shared) {
    let machine = Machine {
        logs: Some(logs),
        ..works()
    };
    let (mut cx, world) = opens(&THIS, vec![machine]);
    click(&mut cx, &row(SHED));
    (cx, world)
}

fn reader(cx: &TestAppContext, account: u64) -> Option<Vec<String>> {
    let row = format!("nodes-log-reader-{account}-row");
    cx.find(&row).map(|_| texts_of(cx, &row))
}

fn says(shown: [&str; 3]) -> Option<Vec<String>> {
    Some(shown.map(str::to_owned).to_vec())
}

#[test]
fn the_owner_sees_who_reads_the_logs_and_takes_it_back_with_one_press() {
    let (mut cx, _) = opened(keeps());
    let stands = |name: &str| says([name, "Allowed since 2026-12-30", "Take back"]);
    assert_eq!(reader(&cx, 20), stands("scout"), "{:?}", cx.texts());
    assert_eq!(reader(&cx, 30), stands("guest"));
    click(&mut cx, "nodes-log-reader-20");
    let takes_back = Op::ChangeLogReaders {
        node: SHED.to_vec(),
        add: Vec::new(),
        remove: vec![20],
    };
    assert_eq!(sent(&cx), [takes_back]);
    let gone = Some(vec!["scout".to_owned(), "Taken back".to_owned()]);
    assert_eq!(
        reader(&cx, 20),
        gone,
        "the next one's button comes nowhere near the finger"
    );
    assert_eq!(reader(&cx, 30), stands("guest"));
    assert!(!shows(&cx, say!(no_agent_reads_the_logs)));
    click(&mut cx, &row(SHED));
    assert_eq!(reader(&cx, 20), None, "{:?}", cx.texts());
    click(&mut cx, "nodes-log-reader-30");
    click(&mut cx, &row(SHED));
    assert!(
        shows(&cx, say!(no_agent_reads_the_logs)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn what_the_network_refuses_is_said_under_the_one_who_still_reads() {
    let (mut cx, world) = opened(keeps());
    world.borrow_mut().refuses = Some("this computer is not yours".into());
    click(&mut cx, "nodes-log-reader-30");
    assert!(shows(&cx, "not yours"), "{:?}", cx.texts());
    let stands = says(["guest", "Allowed since 2026-12-30", "Take back"]);
    assert_eq!(reader(&cx, 30), stands);
}

#[test]
fn a_computer_whose_person_is_asked_each_time_lists_nobody() {
    let (cx, _) = opened(Logs {
        readers: Vec::new(),
        asks_each_time: true,
        ..keeps()
    });
    assert!(shows(&cx, "asks you each time"), "{:?}", cx.texts());
    assert!(!shows(&cx, say!(no_agent_reads_the_logs)));
}

#[test]
fn what_stands_there_from_before_logs_starts_to_keep_one_as_it_stands() {
    let mut machine = works();
    machine.lets(LETTERS);
    machine
        .slots
        .push(sent_its_work(slot(5, LETTERS, Some(vec![READER]))));
    machine.logs = Some(Logs {
        programs: Vec::new(),
        ..keeps()
    });
    let (mut cx, _) = opens(&THIS, vec![machine]);
    click(&mut cx, &row(SHED));
    let unkept = |cx: &TestAppContext| texts_of(cx, "nodes-logs-unkept");
    assert_eq!(unkept(&cx), ["No log is kept of Commands and Letters yet."]);
    click(&mut cx, "nodes-logs-keep");
    let again = [
        placed(SHELL, &[Capability::Shell], named(&[])),
        placed(LETTERS, &needs(LETTERS), named(&[])),
    ];
    assert_eq!(sent(&cx), again);
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1, "one act");
    assert!(cx.find("nodes-logs-unkept").is_none(), "{:?}", cx.texts());
    assert!(shows(&cx, "Answers you and scout"), "nobody new is let in");
}

#[test]
fn a_computer_from_before_logs_says_so_and_one_that_runs_nothing_shows_none() {
    let (cx, _) = opened(Logs {
        readers: Vec::new(),
        answers: false,
        ..keeps()
    });
    let older = "Ducktape on shed keeps no logs yet. Update it there.";
    assert_eq!(texts_of(&cx, "nodes-logs-older"), [older]);
    assert!(reader(&cx, 20).is_none() && cx.find("nodes-logs-keep").is_none());
    let empty = Machine {
        logs: Some(Logs {
            programs: Vec::new(),
            readers: Vec::new(),
            ..keeps()
        }),
        ..shed()
    };
    let (mut cx, _) = opens(&THIS, vec![empty]);
    click(&mut cx, &row(SHED));
    assert!(cx.find("nodes-computer-logs").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_grant_outlives_a_downgrade_and_can_still_be_taken_back() {
    let (mut cx, _) = opened(Logs {
        answers: false,
        ..keeps()
    });
    click(&mut cx, "nodes-log-reader-20");
    assert_eq!(
        sent(&cx),
        [Op::ChangeLogReaders {
            node: SHED.to_vec(),
            add: Vec::new(),
            remove: vec![20],
        }]
    );
    assert!(shows(&cx, say!(taken_back)));
    assert!(cx.find("nodes-logs-keep").is_none());
}
