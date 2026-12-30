//! When a computer says what is used of it: as a run starts where none went on, as one ends, and while any
//! goes on once enough blocks went by with nobody saying it.
use abi::open::Later;

use super::*;

const CPU: u64 = 7_000_000;

fn counts() -> halo::InUse {
    let command = |name: &str| {
        Open::of(&halo::RunInUse {
            name: name.into(),
            cpu_us: Some(CPU),
            ..halo::RunInUse::default()
        })
    };
    halo::InUse {
        cpu_us: Some(2 * CPU),
        runs: vec![
            command("4-9"),
            command("a shell of somebody"),
            command("a-b"),
        ],
        ..halo::InUse::default()
    }
}

fn says(after: Option<u64>) -> Op {
    let run = compute::RunInUse {
        id: 4,
        assigned: 9,
        cpu_us: Some(CPU),
        ..compute::RunInUse::default()
    };
    let used = compute::InUse {
        cpu_us: Some(2 * CPU),
        runs: vec![Open::of(&run)],
        after: Later(after),
        ..compute::InUse::default()
    };
    Op::Uses {
        used: Open::of(&used),
    }
}

fn told(at: u64, runs: usize) -> compute::Use {
    let run = compute::Going {
        id: 4,
        assigned: 9,
        pace: None,
        memory: None,
        files_read: None,
        memory_seen: None,
        said: 1,
        others: 0,
    };
    compute::Use {
        computer: NODE.to_vec(),
        at,
        pace: None,
        cpu_us: None,
        memory: None,
        files_read: None,
        disk: None,
        disk_room: None,
        runs: vec![run; runs],
    }
}

fn answered(at: u64) -> compute::ComputerUse {
    compute::ComputerUse {
        node: NODE.to_vec(),
        computer: NODE.to_vec(),
        at,
        cpus: None,
        cpu_us: None,
        memory: None,
        files_read: None,
        disk: None,
        disk_room: None,
        runs: Vec::new(),
    }
}

fn hears_its_row(node: &mut Node) {
    let row = compute::USES.key(&NODE.to_vec());
    node.hears(&halo::Event::Changed {
        id: crate::used::followed(compute::PROGRAM, &NODE).id,
        since: 10,
        height: 11,
        writes: vec![(row, Some(Vec::new()))],
    })
    .unwrap();
}

#[test]
fn a_run_says_what_is_used_as_it_starts_where_none_went_on_and_as_it_ends() {
    let mut alone = Node::running(vec![kept()]);
    alone.in_use = Some(counts());
    alone.disk_free = Some(9_000);
    alone.adopts().unwrap();
    let twice = [says(None), says(None)];
    assert_eq!(alone.said, twice, "and never the disk apart");
    let mut beside = Node::running(vec![kept()]);
    beside.in_use = Some(counts());
    beside.row = Some(told(5, 1));
    beside.adopts().unwrap();
    assert_eq!(beside.said, [says(Some(5))]);
}

#[test]
fn while_a_run_goes_on_the_next_word_is_said_a_minute_after_the_last_and_by_one_of_them() {
    let mut node = Node::running(Vec::new());
    node.in_use = Some(counts());
    node.row = Some(told(100, 1));
    node.then = Some(answered(100));
    hears_its_row(&mut node);
    assert_eq!(node.asked_at, Some(100 + compute::TOLD_EVERY));
    assert_eq!(node.said, [says(Some(100))]);

    let mut said_since = Node::running(Vec::new());
    said_since.in_use = Some(counts());
    said_since.row = Some(told(100, 1));
    said_since.then = Some(answered(130));
    hears_its_row(&mut said_since);
    assert_eq!(said_since.said, []);
}

#[test]
fn a_computer_that_runs_nothing_waits_for_nothing_and_says_nothing() {
    for row in [None, Some(told(100, 0))] {
        let mut node = Node::running(Vec::new());
        node.in_use = Some(counts());
        node.row = row;
        hears_its_row(&mut node);
        assert_eq!((node.asked_at, node.said.len()), (None, 0));
    }
}
