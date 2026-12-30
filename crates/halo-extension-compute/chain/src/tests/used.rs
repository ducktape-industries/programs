//! What the network uses of a computer, as the computer itself says it: averages of CPUs, a run's share of
//! the machine, and what a run that ended had used, whichever of its end and its last reading comes first.
use abi::open::{Later, Open};
use abi::role::halo::Share;

use super::*;

const GB: u64 = 1 << 30;
const SECOND: u64 = 1_000;

/// A second of one CPU, as a halo counts it.
const CPU_SECOND: u64 = 1_000_000;

/// What a computer counted once it had read its last word.
fn counted(chain: &MockChain, used: &InUse) -> InUse {
    InUse {
        after: Later(uses(chain).map(|(last, _)| last.at)),
        ..used.clone()
    }
}

fn lands(chain: &MockChain, used: &InUse) -> Result<Vec<u8>, Error> {
    let used = Open::of(used);
    from_the_node(chain, &Op::Uses { used })
}

fn said(chain: &MockChain, used: &InUse) -> Result<Vec<u8>, Error> {
    lands(chain, &counted(chain, used))
}

fn of(chain: &MockChain, id: u64, cpu_us: u64, memory: u64) -> RunInUse {
    let Some(State::Handed { call, .. }) = state(chain, id) else {
        panic!("run {id} is handed to no computer")
    };
    RunInUse {
        id,
        assigned: call.assigned,
        cpu_us: Some(cpu_us),
        memory: Some(memory),
        files_read: Some(GB),
        ..RunInUse::default()
    }
}

fn all_of(cpu_us: u64, runs: &[RunInUse]) -> InUse {
    InUse {
        cpu_us: Some(cpu_us),
        memory: Some(runs.iter().filter_map(|run| run.memory).sum()),
        disk: Some(100 * GB),
        disk_room: Some(50 * GB),
        disk_free: Some(400 * GB),
        runs: runs.iter().map(Open::of).collect(),
        ..InUse::default()
    }
}

fn uses(chain: &MockChain) -> Option<(ComputerUse, Vec<RunUse>)> {
    let asked = Query::Uses {
        node: Some(NODE.to_vec()),
        page: PageRequest::first(1),
    };
    let Reply::Uses(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Uses answers what is in use")
    };
    let every = Query::Uses {
        node: None,
        page: PageRequest::first(10),
    };
    let Reply::Uses(every) = chain.query(PROGRAM, &every).unwrap() else {
        panic!("Uses answers what is in use")
    };
    assert_eq!(every.items, page.items, "the one computer that said a word");
    let used = page.items.first()?.read().unwrap();
    let runs = used.runs.iter().map(|run| run.read().unwrap()).collect();
    Some((used, runs))
}

fn ended(chain: &MockChain) -> Vec<EndedRun> {
    let node = NODE.to_vec();
    match chain.query(PROGRAM, &Query::EndedRuns { node }).unwrap() {
        Reply::EndedRuns(runs) => runs.iter().map(|run| run.read().unwrap()).collect(),
        other => panic!("{other:?}"),
    }
}

fn kept(chain: &MockChain, id: u64, outcome: Outcome) {
    let kept = KeptFiles {
        outcome,
        exit_code: None,
        line: "it ended".into(),
        tail: String::new(),
        files: Vec::new(),
        outputs: Vec::new(),
    };
    let ended = Op::KeptFiles {
        id,
        events: 0,
        kept,
    };
    from_the_node(chain, &ended).unwrap();
}

/// Two runs on the one computer that takes them, handed to it in block 10, a second in.
fn two_runs() -> World {
    let world = world();
    let chain = &world.chain;
    offered(chain, OWNER_KEY, NODE, Some(offer(&["here"], true))).unwrap();
    chain.at(10, SECOND);
    run(chain, world.agent, &["here"]);
    run(chain, world.agent, &["here"]);
    assert_eq!([handed(chain, 1), handed(chain, 2)], [Some(NODE); 2]);
    world
}

#[test]
fn a_computer_says_what_is_used_of_it_and_cpus_are_an_average_over_a_minute() {
    let World { chain, .. } = two_runs();
    assert_eq!(uses(&chain), None);
    chain.at(11, 2 * SECOND);
    let first = [of(&chain, 1, 0, 2 * GB)];
    said(&chain, &all_of(5 * CPU_SECOND, &first)).unwrap();
    let (used, runs) = uses(&chain).unwrap();
    assert_eq!((used.at, used.cpus, used.cpu_us), (11, None, Some(0)));
    assert_eq!((used.memory, used.disk), (Some(2 * GB), Some(100 * GB)));
    assert_eq!((runs[0].id, runs[0].cpus), (1, None));
    assert_eq!(runs[0].cpu_us, Some(0));
    assert_eq!(
        (runs[1].id, runs[1].cpu_us, runs[1].memory),
        (2, None, None)
    );

    chain.at(40, 31 * SECOND);
    let sooner = [of(&chain, 1, 9 * CPU_SECOND, GB)];
    said(&chain, &all_of(30 * CPU_SECOND, &sooner)).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.at, used.cpus), (40, None), "too soon for an average");
    assert_eq!(used.cpu_us, Some(25 * CPU_SECOND));

    chain.at(71, 62 * SECOND);
    let both = [
        of(&chain, 1, 122 * CPU_SECOND, 3 * GB),
        of(&chain, 2, 61 * CPU_SECOND, GB),
    ];
    said(&chain, &all_of(185 * CPU_SECOND, &both)).unwrap();
    let (used, runs) = uses(&chain).unwrap();
    assert_eq!(used.cpus, Some(300), "180 seconds of CPU in 60");
    assert_eq!(used.cpu_us, Some(180 * CPU_SECOND));
    let of_each: Vec<_> = runs.iter().map(|run| run.cpus).collect();
    assert_eq!(
        of_each,
        [Some(200), Some(100)],
        "since each was handed over"
    );
    assert_eq!(disks(&chain)[0].free, 400 * GB);
}

#[test]
fn a_run_that_ended_keeps_what_it_used_and_what_it_shared_whatever_its_halo_says_after() {
    let World { chain, .. } = two_runs();
    let most = Share {
        cpu: Some(2_400),
        memory: Some(64 * GB),
        disk: None,
    };
    let its_key = Origin::Signed(NODE.to_vec());
    let lends = halo::Op::Lends {
        most: Open::of(&most),
    };
    chain.submit(its_key, halo::PROGRAM, &lends).unwrap();
    let share = Share {
        cpu: Some(1_600),
        ..Share::default()
    };
    let limit = halo::Op::LimitUse {
        node: NODE.to_vec(),
        to: Open::of(&share),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, halo::PROGRAM, &limit).unwrap();
    chain.at(11, 2 * SECOND);
    let going = [of(&chain, 1, 0, 6 * GB), of(&chain, 2, 0, GB)];
    said(&chain, &all_of(0, &going)).unwrap();
    let last = RunInUse {
        memory: None,
        memory_most: Some(30 * GB),
        ran_out_of_memory: true,
        ..of(&chain, 1, 90 * CPU_SECOND, 0)
    };
    chain.at(20, 31 * SECOND);
    kept(&chain, 1, Outcome::Errored);
    let [run] = &ended(&chain)[..] else {
        panic!("{:?}", ended(&chain));
    };
    assert_eq!((run.id, run.outcome), (1, Outcome::Errored));
    assert_eq!(
        (run.assigned, run.ended, run.took_ms),
        (10, 20, Some(30 * SECOND))
    );
    assert_eq!((run.cpu_us, run.memory), (Some(0), Some(6 * GB)));
    assert_eq!(run.others, Some(100));
    assert_eq!(run.share.as_ref().unwrap().read(), Some(share));

    let left = [last.clone(), of(&chain, 2, CPU_SECOND, GB)];
    said(&chain, &all_of(91 * CPU_SECOND, &left)).unwrap();
    let run = ended(&chain).remove(0);
    assert_eq!(run.cpu_us, Some(90 * CPU_SECOND));
    assert_eq!((run.memory, run.memory_most), (Some(6 * GB), Some(30 * GB)));
    assert!(run.ran_out_of_memory);
    let (_, runs) = uses(&chain).unwrap();
    assert_eq!(runs.len(), 1, "it is no run that goes on");

    said(&chain, &all_of(92 * CPU_SECOND, &left)).unwrap();
    assert_eq!(
        ended(&chain).remove(0),
        run,
        "said once more, it says no more"
    );

    kept(&chain, 2, Outcome::Passed);
    let of_two = RunInUse {
        memory: None,
        ..left[1].clone()
    };
    said(&chain, &all_of(93 * CPU_SECOND, &[of_two])).unwrap();
    let ids: Vec<u64> = ended(&chain).iter().map(|run| run.id).collect();
    assert_eq!(ids, [2, 1], "the newest first");
    let (used, runs) = uses(&chain).unwrap();
    assert_eq!((used.cpus, runs.len()), (None, 0), "nothing goes on there");
}

#[test]
fn a_run_over_before_its_computer_looked_is_told_of_by_its_last_word_alone() {
    let World { chain, .. } = two_runs();
    let run = RunInUse {
        memory: None,
        memory_most: Some(GB),
        ..of(&chain, 1, 3 * CPU_SECOND, 0)
    };
    chain.at(12, 3 * SECOND);
    kept(&chain, 1, Outcome::Passed);
    let before = ended(&chain).remove(0);
    assert_eq!((before.cpu_us, before.others), (None, None));
    said(&chain, &all_of(3 * CPU_SECOND, &[run])).unwrap();
    let after = ended(&chain).remove(0);
    assert_eq!(after.cpu_us, Some(3 * CPU_SECOND));
    assert_eq!((after.memory, after.others), (None, Some(100)));
}

#[test]
fn a_run_its_computer_named_before_it_measured_it_has_no_cpu_time_until_it_does() {
    let World { chain, .. } = two_runs();
    let unmeasured = |id| RunInUse {
        cpu_us: None,
        memory: None,
        files_read: None,
        ..of(&chain, id, 0, 0)
    };
    chain.at(11, 2 * SECOND);
    let both = [unmeasured(1), unmeasured(2)];
    said(&chain, &all_of(0, &both)).unwrap();
    let (_, runs) = uses(&chain).unwrap();
    let time_of_each: Vec<_> = runs.iter().map(|run| run.cpu_us).collect();
    assert_eq!(time_of_each, [None, None]);

    chain.at(20, 11 * SECOND);
    let last = RunInUse {
        memory: None,
        memory_most: Some(GB),
        ..of(&chain, 1, 3 * CPU_SECOND, 0)
    };
    kept(&chain, 1, Outcome::Passed);
    assert_eq!(ended(&chain)[0].cpu_us, None, "it ended unmeasured so far");

    chain.at(71, 62 * SECOND);
    let now = [last, of(&chain, 2, 122 * CPU_SECOND, GB)];
    said(&chain, &all_of(125 * CPU_SECOND, &now)).unwrap();
    assert_eq!(ended(&chain)[0].cpu_us, Some(3 * CPU_SECOND));
    let (_, runs) = uses(&chain).unwrap();
    assert_eq!(runs[0].cpus, Some(200), "since it was handed over");
}

#[test]
fn a_halo_that_counts_from_nothing_again_takes_no_cpu_time_back() {
    let World { chain, .. } = two_runs();
    said(&chain, &all_of(100 * CPU_SECOND, &[])).unwrap();
    chain.at(80, 71 * SECOND);
    said(&chain, &all_of(170 * CPU_SECOND, &[])).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.cpus, used.cpu_us), (Some(100), Some(70 * CPU_SECOND)));
    chain.at(90, 81 * SECOND);
    said(&chain, &all_of(4 * CPU_SECOND, &[])).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.cpus, used.cpu_us), (None, Some(74 * CPU_SECOND)));
}

#[test]
fn a_count_that_lands_after_a_later_one_changes_nothing_that_was_measured() {
    let World { chain, .. } = two_runs();
    let both = |cpu_us| [of(&chain, 1, cpu_us, 2 * GB), of(&chain, 2, 0, GB)];
    said(&chain, &all_of(1_000 * CPU_SECOND, &both(0))).unwrap();
    let earlier = InUse {
        disk_free: Some(GB),
        ..all_of(1_120 * CPU_SECOND, &both(118 * CPU_SECOND))
    };
    let side_by_side = [
        counted(&chain, &all_of(1_122 * CPU_SECOND, &both(120 * CPU_SECOND))),
        counted(&chain, &earlier),
    ];
    chain.at(71, 61 * SECOND);
    lands(&chain, &side_by_side[0]).unwrap();
    let (first, runs) = uses(&chain).unwrap();
    assert_eq!(first.cpu_us, Some(122 * CPU_SECOND));
    chain.at(72, 62 * SECOND);
    lands(&chain, &side_by_side[1]).unwrap();
    let (then, runs_then) = uses(&chain).unwrap();
    assert_eq!((&then, runs_then), (&ComputerUse { at: 72, ..first }, runs));
    assert_eq!(disks(&chain)[0].free, 400 * GB);

    chain.at(100, 90 * SECOND);
    said(&chain, &all_of(1_150 * CPU_SECOND, &both(140 * CPU_SECOND))).unwrap();
    assert_eq!(uses(&chain).unwrap().0.cpu_us, Some(150 * CPU_SECOND));
}

#[test]
fn a_count_that_lands_after_a_later_one_still_says_what_a_run_that_ended_had_used() {
    let World { chain, .. } = two_runs();
    let going = [of(&chain, 1, 0, GB), of(&chain, 2, 0, GB)];
    said(&chain, &all_of(0, &going)).unwrap();
    let last = RunInUse {
        ran_out_of_memory: true,
        ..of(&chain, 1, 9 * CPU_SECOND, GB)
    };
    let earlier = counted(&chain, &all_of(10 * CPU_SECOND, &[last]));
    let left = [of(&chain, 2, CPU_SECOND, GB)];
    let later = counted(&chain, &all_of(11 * CPU_SECOND, &left));
    chain.at(20, 11 * SECOND);
    lands(&chain, &later).unwrap();
    kept(&chain, 1, Outcome::Errored);
    lands(&chain, &earlier).unwrap();
    let run = ended(&chain).remove(0);
    assert_eq!(run.cpu_us, Some(9 * CPU_SECOND));
    assert!(run.ran_out_of_memory);
    let (used, runs) = uses(&chain).unwrap();
    assert_eq!((used.cpu_us, runs.len()), (Some(11 * CPU_SECOND), 1));
}

#[test]
fn an_upgrade_adds_up_anew_the_cpu_time_an_earlier_build_added_more_than_once() {
    let World { chain, .. } = two_runs();
    said(&chain, &all_of(100 * CPU_SECOND, &[])).unwrap();
    chain.at(80, 71 * SECOND);
    said(&chain, &all_of(170 * CPU_SECOND, &[])).unwrap();
    carried_on_from_the_first_move(&chain);
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.cpus, used.cpu_us), (Some(100), Some(0)));
    chain.at(90, 81 * SECOND);
    said(&chain, &all_of(174 * CPU_SECOND, &[])).unwrap();
    assert_eq!(uses(&chain).unwrap().0.cpu_us, Some(4 * CPU_SECOND));
}

#[test]
fn what_others_used_while_no_run_went_on_is_not_the_next_runs() {
    let World { chain, agent } = two_runs();
    said(&chain, &all_of(0, &[])).unwrap();
    chain.at(20, 11 * SECOND);
    kept(&chain, 1, Outcome::Passed);
    kept(&chain, 2, Outcome::Passed);
    chain.at(30, 21 * SECOND);
    said(&chain, &all_of(40 * CPU_SECOND, &[])).unwrap();
    assert_eq!(uses(&chain).unwrap().0.cpu_us, Some(40 * CPU_SECOND));

    chain.at(9_000, 9_000 * SECOND);
    run(&chain, agent, &["here"]);
    said(&chain, &all_of(5_000 * CPU_SECOND, &[])).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.cpus, used.cpu_us), (None, Some(40 * CPU_SECOND)));
    chain.at(9_010, 9_010 * SECOND);
    said(&chain, &all_of(5_020 * CPU_SECOND, &[])).unwrap();
    assert_eq!(uses(&chain).unwrap().0.cpu_us, Some(60 * CPU_SECOND));
}

#[test]
fn a_computer_that_measures_no_cpu_time_is_said_to_have_none_rather_than_nothing() {
    let World { chain, .. } = two_runs();
    let disk_alone = InUse {
        disk: Some(3 * GB),
        ..InUse::default()
    };
    said(&chain, &disk_alone).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!((used.cpus, used.cpu_us, used.memory), (None, None, None));
    assert_eq!(used.disk, Some(3 * GB));
}

#[test]
fn a_computer_goes_by_the_key_of_the_node_beside_its_halo_in_the_figures() {
    let World { chain, .. } = two_runs();
    said(&chain, &InUse::default()).unwrap();
    assert_eq!(uses(&chain).unwrap().0.computer, NODE);
    for (key, other) in [(NODE, RESERVED), (RESERVED, NODE)] {
        let beside = halo::Op::Beside {
            key: other.to_vec(),
        };
        let its_own = Origin::Signed(key.to_vec());
        chain.submit(its_own, halo::PROGRAM, &beside).unwrap();
    }
    said(&chain, &InUse::default()).unwrap();
    let (used, _) = uses(&chain).unwrap();
    assert_eq!(
        (used.node, used.computer),
        (NODE.to_vec(), RESERVED.to_vec())
    );
}

#[test]
fn no_more_ended_runs_are_kept_than_the_newest_twenty() {
    let World { chain, agent } = two_runs();
    for id in 1..=ENDED_KEPT as u64 + 1 {
        if id > 2 {
            run(&chain, agent, &["here"]);
        }
        chain.at(10 + id, id * SECOND);
        kept(&chain, id, Outcome::Passed);
    }
    let ids: Vec<u64> = ended(&chain).iter().map(|run| run.id).collect();
    let newest: Vec<u64> = (2..=ENDED_KEPT as u64 + 1).rev().collect();
    assert_eq!(ids, newest);
}

#[test]
fn only_a_computer_that_runs_compute_says_what_is_used_and_its_word_goes_with_its_slot() {
    let World { chain, .. } = two_runs();
    let used = Op::Uses {
        used: Open::of(&InUse::default()),
    };
    let somebody = Origin::Signed(OTHER_KEY.to_vec());
    let refused = chain.submit(somebody.clone(), PROGRAM, &used).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    said(&chain, &InUse::default()).unwrap();
    chain.at(11, 2 * SECOND);
    kept(&chain, 1, Outcome::Passed);
    unplaced(&chain, &NODE);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    chain.submit(somebody, PROGRAM, &lost).unwrap();
    assert_eq!((uses(&chain), ended(&chain)), (None, Vec::new()));
}
