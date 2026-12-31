use ::program::{Env, MockHost, Work, invalid};
use abi::session::{
    Committed, Declared, Event, Failure, Input, Log, Row, Sent, Session, Standing, Tick, Tip, unled,
};
use abi::{BlobId, Root, Scheme};
use identity_role::Ground;
use sessions_contract::{Op, Query, Reply};
use validators_role::mock::Network;

use crate::{BARRED, CHECKED, COMMITS, PROGRAM, SESSIONS};

const NODE: [u8; 32] = [7; 32];
const OTHER: [u8; 32] = [8; 32];
const CODE: BlobId = BlobId::Sha256([3; 32]);

#[test]
fn an_app_is_answered_what_it_asks_of_the_role() {
    conformance::answers::<sessions_role::Contract, crate::Sessions>();
}

fn declaration() -> Declared {
    Declared {
        tick_micros: 1000,
        commit_every: 10,
    }
}

/// It never was the key of the account.
const NEVER: u64 = 0;
const STILL: u64 = u64::MAX;

fn its_key_until(host: &MockHost, left: u64) {
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::IDENTITY),
        Box::new(move |_, asked| match abi::decode(asked) {
            Ok(identity_role::Query::ActsAs {
                among,
                on: Ground::Key { since, .. },
            }) => {
                let acts = if left > since { among } else { Vec::new() };
                Ok(abi::encode(&identity_role::Reply::MayActFor(acts)))
            }
            other => Err(invalid(format!("{other:?}"))),
        }),
    );
}

fn proofs_hold(host: &MockHost, hold: bool) {
    host.borrow_mut().verifier = Some(Box::new(move |_, _, _, _, _| hold));
}

fn session() -> Session {
    Session {
        program: "square".into(),
        room: "plaza".into(),
    }
}

fn host() -> MockHost {
    let host = MockHost::default();
    <crate::Sessions as ::program::Program>::init(&host.exec(at(0)), &[]).expect("founded");
    members_are(&host, &[NODE, OTHER]);
    program_runs(&host, true);
    its_key_until(&host, STILL);
    let code = abi::Blob {
        kind: "program".into(),
        body: b"square".to_vec(),
    };
    host.borrow_mut().blobs.insert(CODE, code);
    host
}

fn program_runs(host: &MockHost, runs: bool) {
    let entry = runs.then(|| programs_role::Entry {
        program: "square".into(),
        code: CODE,
        params: Vec::new(),
    });
    let answer = programs::Reply::Program { height: 1, entry };
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_, _| Ok(abi::encode(&answer))),
    );
}

fn at(height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM)
    }
}

fn run(host: &MockHost, env: Env, op: Op) -> Result<(), ::program::Error> {
    host.attempt(|| <crate::Sessions as ::program::Program>::execute(&host.exec(env), op))
}

fn declared(host: &MockHost) {
    declared_at(host, 1);
}

fn declared_at(host: &MockHost, height: u64) {
    let env = at(height).from_program("square", None);
    let op = Op::Declare {
        room: "plaza".into(),
        declared: Some(declaration()),
    };
    run(host, env, op).expect("square declares its room");
}

fn claimed(host: &MockHost, key: [u8; 32], height: u64) -> Result<(), ::program::Error> {
    run(host, at(height).signed(key, None), Op::Claim(session()))
}

fn row(host: &MockHost) -> Row {
    let ctx = host.query(at(1));
    SESSIONS
        .get(&ctx, &("square".into(), "plaza".into()))
        .expect("the row decodes")
        .expect("the row is kept")
}

fn committed(host: &MockHost, index: u64) -> Committed {
    use ::program::Program;
    let asked = Query::Commits {
        session: session(),
        after: index.checked_sub(1),
        limit: 1,
    };
    match crate::Sessions::query(&host.query(at(1)), asked) {
        Ok(Reply::Commits(mut page)) => {
            let (at, committed) = page.pop().expect("a commit is kept");
            assert_eq!(at, index, "the commit is kept");
            committed
        }
        other => panic!("the role answered {other:?}"),
    }
}

fn moved(account: u64, seq: u64) -> Input {
    Input {
        account,
        event: Event::Sent(Sent {
            seq,
            body: vec![1],
            scheme: Scheme::Ed25519,
            key: vec![account as u8; 32],
            proof: vec![2; 64],
        }),
    }
}

fn state(position: u8) -> Vec<(Vec<u8>, Vec<u8>)> {
    match position {
        0 => Vec::new(),
        _ => vec![(b"pos/5".to_vec(), vec![position])],
    }
}

fn root(host: &MockHost, position: u8) -> Root {
    let ctx = host.query(at(1));
    let entries = state(position);
    abi::session::state_root(
        entries.iter().map(|(key, value)| (key, value)),
        &mut |bytes: &[u8]| ctx.sha256(bytes.to_vec()),
    )
}

fn log(row: &Row, to: u64, snapshot: u8, ticks: Vec<Tick>) -> Log {
    Log {
        session: session(),
        code: CODE,
        from: row.tip.next,
        to,
        snapshot: state(snapshot),
        present: row.tip.present.clone(),
        ticks,
    }
}

fn first_log(host: &MockHost) -> Log {
    let ticks = vec![
        Tick {
            tick: 2,
            inputs: vec![
                Input {
                    account: 5,
                    event: Event::Joined,
                },
                moved(5, 2),
            ],
            root: root(host, 1),
        },
        Tick {
            tick: 6,
            inputs: vec![moved(5, 6)],
            root: root(host, 2),
        },
    ];
    log(&row(host), 9, 0, ticks)
}

#[test]
fn a_program_declares_its_own_room_and_a_signed_frame_declares_none() {
    let host = host();
    declared(&host);
    let row = row(&host);
    assert_eq!(row.declared, declaration());
    assert_eq!(row.leader, None);
    assert_eq!(row.tip.next, 0);
    let signed = Op::Declare {
        room: "lobby".into(),
        declared: Some(declaration()),
    };
    run(&host, at(1).signed(NODE, None), signed).expect_err("only a program declares");
}

#[test]
fn a_member_claims_and_another_waits_until_the_leader_misses_two_periods() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims an open session");
    claimed(&host, OTHER, 25).expect_err("the leader has not missed its deadline");
    claimed(&host, [9; 32], 40).expect_err("a stranger is no member");
    claimed(&host, OTHER, 26).expect("the leader missed two periods");
    assert_eq!(row(&host).leader, Some(OTHER.to_vec()));
}

#[test]
fn a_commit_chains_on_the_tip_and_moves_it_with_presence() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    let log = first_log(&host);
    run(&host, at(8).signed(OTHER, None), Op::Commit(log.clone()))
        .expect_err("only the leader commits");
    run(&host, at(8).signed(NODE, None), Op::Commit(log)).expect("the leader commits");
    let row = row(&host);
    assert_eq!(row.commits, 1);
    assert_eq!(row.tip.next, 10);
    assert_eq!(row.tip.root, root(&host, 2));
    assert_eq!(row.tip.present, vec![5]);
    assert_eq!(row.since, 8);
    let commit = committed(&host, 0).commit;
    assert_eq!(
        (commit.from, commit.to, commit.end_root),
        (0, 9, root(&host, 2))
    );
    let stale = Log {
        from: 0,
        ..first_log(&host)
    };
    run(&host, at(9).signed(NODE, None), Op::Commit(stale))
        .expect_err("the next commit starts at the tip");
}

#[test]
fn a_log_whose_ticks_leave_its_range_is_refused() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    let outside = Log {
        to: 4,
        ..first_log(&host)
    };
    run(&host, at(8).signed(NODE, None), Op::Commit(outside))
        .expect_err("tick 6 is past the range's end");
}

fn settle(host: &MockHost, replayed: Root) -> Result<(), ::program::Error> {
    host.borrow_mut().replayed = Some(replayed);
    let op = Op::Settle {
        session: session(),
        commit: 0,
        position: 1,
        state: Vec::new(),
    };
    run(host, at(30).signed([9; 32], Some(4)), op)
}

fn two_commits(host: &MockHost) {
    declared(host);
    claimed(host, NODE, 5).expect("a member claims");
    run(host, at(8).signed(NODE, None), Op::Commit(first_log(host))).expect("first commit");
    let second = log(
        &row(host),
        19,
        2,
        vec![Tick {
            tick: 12,
            inputs: vec![moved(5, 11)],
            root: root(host, 3),
        }],
    );
    run(host, at(18).signed(NODE, None), Op::Commit(second)).expect("second commit");
}

#[test]
fn a_tick_that_replays_to_its_signed_root_is_not_settled() {
    let host = host();
    two_commits(&host);
    settle(&host, root(&host, 2)).expect_err("the tick is honest");
    assert_eq!(committed(&host, 0).standing, Standing::Standing);
}

#[test]
fn a_forged_tick_voids_its_commit_and_the_ones_after_and_bars_its_node() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the kernel replays another root");
    assert_eq!(
        committed(&host, 0).standing,
        Standing::Forged {
            position: 1,
            replayed: Root([9; 32]),
        }
    );
    assert_eq!(committed(&host, 1).standing, Standing::Voided { by: 0 });
    let row = row(&host);
    assert_eq!(row.leader, None);
    assert_eq!(row.redo, vec![0], "and commit 1 after it");
    assert_eq!(row.tip.next, 0);
    assert_eq!(row.tip.present, Vec::<u64>::new());
    let ctx = host.query(at(1));
    assert!(BARRED.has(&ctx, &NODE.to_vec()));
    claimed(&host, NODE, 31).expect_err("the forger leads no session again");
}

#[test]
fn a_voided_commit_is_committed_again_with_its_same_inputs_first() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the tick is forged");
    claimed(&host, OTHER, 31).expect("another member takes over");
    let mut changed = first_log(&host);
    changed.ticks[1].inputs = vec![moved(5, 9)];
    run(&host, at(32).signed(OTHER, None), Op::Commit(changed))
        .expect_err("the inputs differ from the voided commit's");
    let mut honest = first_log(&host);
    honest.ticks[1].root = Root([9; 32]);
    run(&host, at(33).signed(OTHER, None), Op::Commit(honest)).expect("the same inputs again");
    let row = row(&host);
    assert_eq!(row.redo, vec![1]);
    assert_eq!(row.tip.root, Root([9; 32]));
}

fn commits(host: &MockHost, height: u64, log: Log) -> Result<(), ::program::Error> {
    run(host, at(height).signed(NODE, None), Op::Commit(log))
}

fn played(host: &MockHost, to: u64, ticks: Vec<(u64, Input)>) -> Log {
    let ticks = ticks
        .into_iter()
        .map(|(tick, input)| Tick {
            tick,
            inputs: vec![input],
            root: root(host, 2),
        })
        .collect();
    log(&row(host), to, 2, ticks)
}

fn joined(account: u64) -> Input {
    Input {
        account,
        event: Event::Joined,
    }
}

fn gone(account: u64) -> Input {
    Input {
        account,
        event: Event::Left,
    }
}

#[test]
fn a_key_that_left_its_account_undoes_nothing_it_signed_before() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    its_key_until(&host, NEVER);
    commits(&host, 8, first_log(&host)).expect_err("it never was the account's key");
    its_key_until(&host, 1);
    commits(&host, 8, first_log(&host)).expect_err("it left before anyone led the session");
    its_key_until(&host, 6);
    commits(&host, 8, first_log(&host)).expect("it left after the input was taken");
    let second = |tick| played(&host, 19, vec![(tick, moved(5, tick))]);
    its_key_until(&host, 5);
    commits(&host, 18, second(12)).expect_err("it left by the claim, before the first commit");
    its_key_until(&host, 7);
    commits(&host, 18, second(12)).expect("it left as the first commit was on its way");
    let third = played(&host, 29, vec![(22, moved(5, 22))]);
    commits(&host, 28, third.clone()).expect_err("it left before the first commit landed");
    its_key_until(&host, 9);
    commits(&host, 28, third).expect("it left after the first commit landed");
}

#[test]
fn a_commit_takes_whatever_numbers_its_room_was_sent() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    commits(&host, 8, first_log(&host)).expect("the first commit");
    let counted_from_zero = vec![(12, moved(5, 0)), (13, moved(5, 1))];
    commits(&host, 18, played(&host, 19, counted_from_zero)).expect("an older app's inputs");
    let numbered_by_the_tick = vec![(22, moved(5, 21)), (23, moved(5, 23))];
    commits(&host, 28, played(&host, 29, numbered_by_the_tick)).expect("a newer app's inputs");
}

#[test]
fn a_commit_keeps_nothing_of_a_player_who_left() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    commits(&host, 8, first_log(&host)).expect("the first commit");
    let visits = (0..200)
        .flat_map(|visitor| {
            let tick = 20 + visitor * 3;
            let account = 100 + visitor;
            [
                (tick, joined(account)),
                (tick + 1, moved(account, tick + 1)),
                (tick + 2, gone(account)),
            ]
        })
        .collect();
    commits(&host, 18, played(&host, 1000, visits)).expect("two hundred visits");
    assert_eq!(row(&host).tip.present, [5]);
}

fn check(host: &MockHost, key: [u8; 32], commits: u64) -> Result<(), ::program::Error> {
    let op = Op::Checked {
        session: session(),
        commits,
    };
    run(host, at(40).signed(key, None), op)
}

fn kept(host: &MockHost) -> Vec<u64> {
    let ctx = host.query(at(1));
    let rows = COMMITS.all(&ctx).expect("the commits decode");
    rows.into_iter().map(|((_, index), _)| index).collect()
}

fn blobs(host: &MockHost, kind: &str) -> usize {
    let host = host.borrow();
    host.blobs.values().filter(|blob| blob.kind == kind).count()
}

fn five_commits(host: &MockHost) {
    two_commits(host);
    for (height, to, snapshot) in [(28, 29, 3), (38, 39, 2), (48, 49, 2)] {
        let log = Log {
            snapshot: state(snapshot),
            ..played(host, to, vec![(to - 5, moved(5, to - 5))])
        };
        commits(host, height, log).expect("the leader commits");
    }
}

#[test]
fn a_commit_more_than_two_thirds_of_the_validators_passed_is_settled_and_let_go() {
    let host = host();
    five_commits(&host);
    let third = [9; 32];
    members_are(&host, &[NODE, OTHER, third]);
    assert_eq!((kept(&host).len(), blobs(&host, crate::LOG_KIND)), (5, 5));
    check(&host, [1; 32], 5).expect_err("only a validator says so");
    check(&host, NODE, 6).expect_err("the session holds five");
    check(&host, NODE, 5).expect("a validator passed them all");
    check(&host, NODE, 5).expect_err("it said so already");
    check(&host, OTHER, 5).expect("another did too");
    assert_eq!(
        kept(&host).len(),
        5,
        "two of three is not more than two thirds"
    );
    settle(&host, root(&host, 2)).expect_err("the tick is honest, and may still be disputed");
    check(&host, third, 2).expect("the third passed two");
    assert_eq!(kept(&host), [2, 3, 4]);
    assert_eq!(blobs(&host, crate::LOG_KIND), 3);
    let refusal = settle(&host, Root([9; 32])).expect_err("it is settled for good");
    assert!(refusal.message.contains("settled for good"), "{refusal:?}");
    check(&host, third, 5).expect("the third passed them all");
    assert_eq!(kept(&host), [4], "the next leader starts from the last");
    assert!(host.borrow().blobs.contains_key(&CODE), "the code it ran");
}

#[test]
fn a_validator_who_is_none_any_more_counts_for_nothing() {
    let host = host();
    five_commits(&host);
    check(&host, NODE, 5).expect("a validator passed them all");
    let third = [9; 32];
    members_are(&host, &[OTHER, third]);
    check(&host, OTHER, 5).expect("another did too");
    assert_eq!(kept(&host).len(), 5);
    let ctx = host.query(at(1));
    assert_eq!(CHECKED.all(&ctx).expect("they decode").len(), 1);
    check(&host, third, 5).expect("both of today's did");
    assert_eq!(kept(&host), [4]);
}

#[test]
fn a_commit_to_be_committed_again_is_kept_whoever_passed_it() {
    let host = host();
    five_commits(&host);
    let forged = Op::Settle {
        session: session(),
        commit: 2,
        position: 0,
        state: Vec::new(),
    };
    host.borrow_mut().replayed = Some(Root([9; 32]));
    run(&host, at(50).signed([9; 32], Some(4)), forged).expect("commit 2 is forged");
    assert_eq!(row(&host).redo, [2]);
    for key in [NODE, OTHER] {
        check(&host, key, 5).expect("every commit is dealt with");
    }
    assert_eq!(kept(&host), [2, 3, 4]);
    proofs_hold(&host, false);
    unsigned(&host, 3, 0).expect("the leader that makes it again finds a made-up input");
    claimed(&host, OTHER, 51).expect("another member takes over");
    let again = Log {
        snapshot: state(3),
        ..played(&host, 29, vec![(24, moved(5, 24))])
    };
    let commits = |height, log| run(&host, at(height).signed(OTHER, None), Op::Commit(log));
    commits(52, again).expect("it is committed again");
    commits(53, played(&host, 39, Vec::new())).expect("less what its node sent");
    let last = played(&host, 49, vec![(44, moved(5, 44))]);
    commits(54, last).expect("the last of them");
    assert_eq!(wrote(&host), 3, "who first wrote each of them");
    for key in [NODE, OTHER] {
        check(&host, key, 8).expect("nothing is left to commit again");
    }
    assert_eq!((kept(&host), wrote(&host)), (vec![7], 1));
    assert_eq!(rows_under(&host, "voided/"), 0, "a run goes with its last");
}

fn wrote(host: &MockHost) -> usize {
    rows_under(host, "wrote/")
}

fn rows_under(host: &MockHost, prefix: &str) -> usize {
    let host = host.borrow();
    let under = |key: &&Vec<u8>| key.starts_with(prefix.as_bytes());
    host.state.keys().filter(under).count()
}

fn unsigned(host: &MockHost, commit: u64, position: u64) -> Result<(), ::program::Error> {
    let op = Op::Unsigned {
        session: session(),
        commit,
        position,
        input: 0,
    };
    run(host, at(30).signed([9; 32], Some(4)), op)
}

#[test]
fn an_input_its_key_signed_is_not_settled() {
    let host = host();
    two_commits(&host);
    proofs_hold(&host, true);
    unsigned(&host, 0, 1).expect_err("the proof is its key's");
    assert_eq!(committed(&host, 0).standing, Standing::Standing);
}

#[test]
fn an_unsigned_input_voids_its_commit_which_is_committed_again_with_only_who_came_and_left() {
    let host = host();
    two_commits(&host);
    proofs_hold(&host, false);
    its_key_until(&host, NEVER);
    unsigned(&host, 0, 1).expect("the proof is not its key's");
    assert_eq!(
        committed(&host, 0).standing,
        Standing::Unsigned {
            position: 1,
            input: 0
        }
    );
    assert_eq!(committed(&host, 1).standing, Standing::Voided { by: 0 });
    let voided = row(&host);
    assert_eq!((voided.leader, voided.redo), (None, vec![0]));
    claimed(&host, OTHER, 31).expect("another member takes over");
    run(
        &host,
        at(32).signed(OTHER, None),
        Op::Commit(first_log(&host)),
    )
    .expect_err("the unsigned input is committed again");
    let mut less_that_one = first_log(&host);
    less_that_one.ticks.truncate(1);
    run(&host, at(33).signed(OTHER, None), Op::Commit(less_that_one))
        .expect_err("a node that made up one input is believed for none");
    run(
        &host,
        at(34).signed(OTHER, None),
        Op::Commit(less_what_was_sent(&host)),
    )
    .expect("the range again, its keys not asked again");
    assert_eq!(row(&host).redo, vec![1]);
}

fn less_what_was_sent(host: &MockHost) -> Log {
    let mut log = first_log(host);
    log.ticks.truncate(1);
    log.ticks[0].inputs.truncate(1);
    log
}

#[test]
fn inputs_one_node_made_up_bar_nobody_who_commits_its_ranges_again() {
    let host = host();
    two_commits(&host);
    proofs_hold(&host, false);
    unsigned(&host, 0, 1).expect("a made-up input");
    unsigned(&host, 0, 0).expect_err("the commit is found unsigned once");
    claimed(&host, OTHER, 31).expect("another member takes over");
    run(
        &host,
        at(32).signed(OTHER, None),
        Op::Commit(less_what_was_sent(&host)),
    )
    .expect("the first range");
    unsigned(&host, 1, 0).expect("a voided commit holds a made-up input too");
    let left = row(&host);
    let empty = log(&left, 19, 1, Vec::new());
    assert_eq!((left.leader, left.redo), (Some(OTHER.to_vec()), vec![1]));
    run(&host, at(33).signed(OTHER, None), Op::Commit(empty)).expect("the second range");
    assert_eq!(row(&host).redo, Vec::<u64>::new());
    for again in [2, 3] {
        assert_eq!(committed(&host, again).standing, Standing::Standing);
        unsigned(&host, again, 0).expect_err("no made-up input is left");
    }
    unsigned(&host, 1, 0).expect_err("the commit is committed again");
    let ctx = host.query(at(1));
    assert!(BARRED.has(&ctx, &NODE.to_vec()));
    assert!(!BARRED.has(&ctx, &OTHER.to_vec()));
}

#[test]
fn a_voided_commits_made_up_input_bars_who_wrote_it_and_not_who_repeated_it() {
    const THIRD: [u8; 32] = [6; 32];
    let host = host();
    two_commits(&host);
    members_are(&host, &[NODE, OTHER, THIRD]);
    settle(&host, Root([9; 32])).expect("the tick is forged");
    claimed(&host, OTHER, 31).expect("another member takes over");
    run(
        &host,
        at(32).signed(OTHER, None),
        Op::Commit(first_log(&host)),
    )
    .expect("the first range again");
    run(&host, at(33).signed(OTHER, None), Op::Release(session())).expect("released");
    claimed(&host, THIRD, 34).expect("a third member takes over");
    let second = Log {
        ticks: vec![Tick {
            tick: 12,
            inputs: vec![moved(5, 11)],
            root: root(&host, 3),
        }],
        ..log(&row(&host), 19, 2, Vec::new())
    };
    run(&host, at(35).signed(THIRD, None), Op::Commit(second)).expect("the second range again");
    let forged = Op::Settle {
        session: session(),
        commit: 2,
        position: 0,
        state: Vec::new(),
    };
    host.borrow_mut().replayed = Some(Root([8; 32]));
    run(&host, at(36).signed(NODE, None), forged).expect("the first range is forged again");
    lifted(&host, NODE).expect("the vote lifts what its forged tick barred");
    proofs_hold(&host, false);
    unsigned(&host, 3, 0).expect("the second range holds a made-up input");
    assert_eq!(row(&host).redo, vec![2]);
    let mut at_fault = vec![NODE.to_vec(), OTHER.to_vec()];
    at_fault.sort();
    assert_eq!(barred(&host), at_fault);
}

#[test]
fn a_commit_voided_for_a_forged_tick_can_still_be_found_unsigned() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the tick is forged");
    proofs_hold(&host, false);
    unsigned(&host, 0, 1).expect("it holds a made-up input too");
    claimed(&host, OTHER, 31).expect("another member takes over");
    run(
        &host,
        at(32).signed(OTHER, None),
        Op::Commit(first_log(&host)),
    )
    .expect_err("the made-up input is committed again");
    run(
        &host,
        at(33).signed(OTHER, None),
        Op::Commit(less_what_was_sent(&host)),
    )
    .expect("only who joined");
}

#[test]
fn a_leader_that_made_up_an_input_in_a_voided_commit_leads_no_longer() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the tick is forged");
    lifted(&host, NODE).expect("the vote lifts it");
    claimed(&host, NODE, 33).expect("it leads again");
    proofs_hold(&host, false);
    unsigned(&host, 0, 1).expect("the commit it forged holds a made-up input too");
    let left = row(&host);
    assert_eq!((left.leader, left.redo), (None, vec![0]));
    assert_eq!(barred(&host), [NODE.to_vec()]);
    claimed(&host, OTHER, 34).expect("another member takes over at once");
}

#[test]
fn a_made_up_input_bars_who_wrote_it_and_never_a_node_that_had_to_repeat_it() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the first commit's tick is forged");
    claimed(&host, OTHER, 31).expect("another member takes over");
    run(
        &host,
        at(32).signed(OTHER, None),
        Op::Commit(first_log(&host)),
    )
    .expect("the voided commit again, with the inputs it was written with");
    lifted(&host, NODE).expect("the vote lifts what the forged tick barred");
    proofs_hold(&host, false);
    let op = Op::Unsigned {
        session: session(),
        commit: 2,
        position: 1,
        input: 0,
    };
    run(&host, at(33).signed([9; 32], Some(4)), op).expect("the proof is not its key's");
    let ctx = host.query(at(33));
    assert!(!BARRED.has(&ctx, &OTHER.to_vec()));
    assert_eq!(barred(&host), [NODE.to_vec()]);
    claimed(&host, OTHER, 34).expect("the honest node leads on");
}

fn lifted(host: &MockHost, node: [u8; 32]) -> Result<(), ::program::Error> {
    let vote = at(32).from_program(MockHost::role(abi::role::VALIDATORS), None);
    let node = node.to_vec();
    run(host, vote, Op::Lift { node })
}

fn barred(host: &MockHost) -> Vec<Vec<u8>> {
    use ::program::Program;
    let asked = Query::Barred {
        after: None,
        limit: 20,
    };
    match crate::Sessions::query(&host.query(at(1)), asked).unwrap() {
        Reply::Barred(keys) => keys,
        other => panic!("not the barred nodes: {other:?}"),
    }
}

#[test]
fn only_the_validators_vote_lets_a_barred_node_lead_again() {
    let host = host();
    two_commits(&host);
    settle(&host, Root([9; 32])).expect("the tick is forged");
    let lift = Op::Lift {
        node: NODE.to_vec(),
    };
    run(&host, at(31).signed(NODE, None), lift).expect_err("the forger lifts nothing");
    lifted(&host, NODE).expect("the vote lifts it");
    assert_eq!(barred(&host), Vec::<Vec<u8>>::new());
    claimed(&host, NODE, 33).expect("it leads again");
    lifted(&host, NODE).expect_err("it is barred no longer");
}

fn members_are(host: &MockHost, keys: &[[u8; 32]]) {
    Network::of(keys.iter().map(|key| key.to_vec())).sits_in(host);
}

#[test]
fn a_node_no_longer_a_member_commits_no_more() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    members_are(&host, &[OTHER]);
    run(
        &host,
        at(8).signed(NODE, None),
        Op::Commit(first_log(&host)),
    )
    .expect_err("a node the validators removed commits no more");
}

#[test]
fn an_ended_session_keeps_its_commits_and_goes_on_from_them_when_declared_again() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    run(
        &host,
        at(8).signed(NODE, None),
        Op::Commit(first_log(&host)),
    )
    .expect("first commit");
    let end = Op::Declare {
        room: "plaza".into(),
        declared: None,
    };
    run(&host, at(9).from_program("square", None), end).expect("square ends its room");
    let kept = row(&host);
    assert!(kept.ended);
    assert_eq!((kept.leader, kept.commits), (None, 1));
    claimed(&host, NODE, 10).expect_err("no one leads an ended session");
    declared(&host);
    let again = row(&host);
    assert!(!again.ended);
    assert_eq!((again.commits, again.tip.next), (1, 10));
    assert_eq!(committed(&host, 0).commit.to, 9);
}

#[test]
fn a_node_claims_commits_reads_and_releases_as_carrier_entries() {
    use ::program::Program;
    use abi::carrier::{self, sessions};
    let host = host();
    declared(&host);
    let act = |height: u64, act: sessions::Act| {
        let ctx = host.exec(at(height).signed(NODE, None));
        host.attempt(|| crate::Sessions::carrier(&ctx, carrier::Act::Sessions(act)))
    };
    let claim = carrier::Act::Sessions(sessions::Act::Claim(session()));
    let asked = host.query(at(5).signed(NODE, None));
    assert!(
        crate::Sessions::carrier_access(&asked, &claim)
            .unwrap()
            .is_empty()
    );
    act(5, sessions::Act::Claim(session())).expect("a member claims through the carrier");
    act(8, sessions::Act::Commit(first_log(&host)))
        .expect("the leader commits through the carrier");
    let read =
        |read| crate::Sessions::read(&host.query(at(9)), carrier::Read::Sessions(read)).unwrap();
    let listed = sessions::Read::Sessions {
        after: None,
        limit: 8,
    };
    assert_eq!(
        read(listed),
        carrier::Answer::Sessions(sessions::Answer::Sessions(vec![(session(), row(&host))]))
    );
    let commits = sessions::Read::Commits {
        session: session(),
        after: None,
        limit: 8,
    };
    assert_eq!(
        read(commits),
        carrier::Answer::Sessions(sessions::Answer::Commits(vec![(0, committed(&host, 0))]))
    );
    act(9, sessions::Act::Release(session())).expect("the leader releases through the carrier");
    assert_eq!(row(&host).leader, None);
}

#[test]
fn a_session_whose_program_no_longer_runs_reads_ended_and_no_one_claims_it() {
    use ::program::Program;
    use abi::carrier::{self, sessions};
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    program_runs(&host, false);
    let queried = crate::Sessions::query(
        &host.query(at(6)),
        sessions_contract::Query::Session(session()),
    )
    .expect("the role answers its session");
    let sessions_contract::Reply::Session(Some(queried)) = queried else {
        panic!("the session is kept");
    };
    assert!(queried.ended);
    let listed = sessions::Read::Sessions {
        after: None,
        limit: 8,
    };
    let read = crate::Sessions::read(&host.query(at(6)), carrier::Read::Sessions(listed))
        .expect("the role lists its sessions");
    let carrier::Answer::Sessions(sessions::Answer::Sessions(rows)) = read else {
        panic!("the role answers sessions");
    };
    assert!(rows.iter().all(|(_, row)| row.ended));
    run(&host, at(6).signed(NODE, None), Op::Release(session()))
        .expect("its leader still releases it");
    claimed(&host, OTHER, 7).expect_err("no one leads a session whose program no longer runs");
    let kept = row(&host);
    assert_eq!((kept.ended, kept.leader), (false, None));
}

#[test]
fn a_session_goes_on_once_its_program_runs_again() {
    let host = host();
    declared(&host);
    program_runs(&host, false);
    claimed(&host, NODE, 5).expect_err("its program does not run");
    program_runs(&host, true);
    claimed(&host, NODE, 6).expect("a member claims it once its program runs again");
}

fn lets_go(host: &MockHost, height: u64) -> Result<(), ::program::Error> {
    let anyone = at(height).signed([9; 32], Some(4));
    run(host, anyone, Op::LetGo(session()))
}

#[test]
fn a_room_goes_with_all_that_is_kept_of_it_once_its_program_was_removed() {
    let host = host();
    five_commits(&host);
    settle(&host, Root([9; 32])).expect("the kernel replays another root");
    check(&host, OTHER, 1).expect("a validator passed one");
    claimed(&host, OTHER, 31).expect("another member takes over");
    failed(&host, OTHER, 32).expect("and cannot run it");
    lets_go(&host, 50).expect_err("its program runs");
    assert_eq!(row(&host).commits, 5);
    program_runs(&host, false);
    lets_go(&host, 51).expect("anyone lets go of what is left");
    let left = [
        "session/", "commit/", "opening/", "checked/", "settled/", "voided/", "failure/",
    ];
    let left: Vec<&str> = left
        .into_iter()
        .filter(|rows| rows_under(&host, rows) > 0)
        .collect();
    assert_eq!(left, Vec::<&str>::new());
    assert_eq!(blobs(&host, crate::LOG_KIND), 0);
    assert_eq!(rows_under(&host, "clock/"), 1);
    lets_go(&host, 52).expect_err("there is no such room any more");
    program_runs(&host, true);
    declared(&host);
    let Row { commits, tip, .. } = row(&host);
    assert_eq!((commits, tip.root), (0, root(&host, 0)), "it starts empty");
    assert_eq!(
        tip.next, 50,
        "no input signed in the old room, the voided commits' included, is of a tick to come"
    );
    assert_eq!(rows_under(&host, "clock/"), 0);
}

#[test]
fn a_room_of_many_commits_goes_page_by_page() {
    let host = host();
    two_commits(&host);
    let kept_now = committed(&host, 1);
    let key = ("square".to_owned(), "plaza".to_owned());
    let ctx = host.exec(at(20));
    for index in 2..70 {
        COMMITS.put(&ctx, &(key.clone(), index), &kept_now);
    }
    let many = Row {
        commits: 70,
        ..row(&host)
    };
    SESSIONS.put(&ctx, &key, &many);
    program_runs(&host, false);
    lets_go(&host, 21).expect("the first page");
    assert_eq!((kept(&host).len(), row(&host).commits), (6, 70));
    lets_go(&host, 22).expect("the last page");
    assert_eq!((kept(&host).len(), rows_under(&host, "session/")), (0, 0));
}

fn failed(host: &MockHost, key: [u8; 32], height: u64) -> Result<(), ::program::Error> {
    let op = Op::Fail {
        session: session(),
        code: CODE,
        reason: unled::CODE_MISSING.into(),
        detail: "this network names no such blob".into(),
    };
    run(host, at(height).signed(key, None), op)
}

fn failure(host: &MockHost) -> Option<Failure> {
    use ::program::Program;
    let asked = sessions_contract::Query::Failure(session());
    match crate::Sessions::query(&host.query(at(1)), asked) {
        Ok(sessions_contract::Reply::Failure(failure)) => failure,
        other => panic!("the role answered {other:?}"),
    }
}

#[test]
fn a_room_no_node_can_run_says_why_until_one_leads_it() {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    failed(&host, OTHER, 6).expect_err("only the leader says why it cannot");
    failed(&host, NODE, 6).expect("the leader cannot run the room");
    let told = failure(&host).expect("the room says why");
    assert_eq!(told.reason, unled::CODE_MISSING);
    assert_eq!((told.by, told.height), (NODE.to_vec(), 6));
    let kept = row(&host);
    assert_eq!((kept.leader, kept.since), (None, 6));
    claimed(&host, OTHER, 16).expect("one node's failure closes the room for no other");
    assert_eq!(failure(&host), None);
    run(
        &host,
        at(17).signed(OTHER, None),
        Op::Commit(first_log(&host)),
    )
    .expect("it runs there");
    run(&host, at(18).signed(OTHER, None), Op::Release(session())).expect("released");
    assert_eq!(failure(&host), None);
}

fn fails_on(host: &MockHost, key: [u8; 32], height: u64) {
    claimed(host, key, height).expect("a member claims");
    failed(host, key, height).expect("it cannot run the room");
}

#[test]
fn a_room_that_did_not_fail_keeps_its_turns_when_declared_again() {
    let host = host();
    declared(&host);
    declared_at(&host, 40);
    assert_eq!(row(&host).since, 1);
}

#[test]
fn a_failed_room_opens_again_only_once_no_member_has_a_turn_left() {
    let host = host();
    declared(&host);
    fails_on(&host, NODE, 6);
    declared_at(&host, 7);
    declared_at(&host, 16);
    assert_eq!(row(&host).since, 6, "the other member's turn is not over");
    declared_at(&host, 17);
    assert_eq!(row(&host).since, 17, "the other member let its turn pass");
    fails_on(&host, NODE, 18);
    fails_on(&host, OTHER, 28);
    declared_at(&host, 29);
    assert_eq!(row(&host).since, 29, "every member failed");
    declared_at(&host, 30);
    assert_eq!(row(&host).since, 29, "every member has its turn again");
    assert!(failure(&host).is_some(), "no node leads it yet");
}

#[test]
fn a_barred_node_has_no_turn_left() {
    let host = host();
    declared(&host);
    BARRED.insert(&host.exec(at(1)), &OTHER.to_vec());
    fails_on(&host, NODE, 6);
    declared_at(&host, 7);
    assert_eq!(row(&host).since, 7);
}

#[test]
fn a_room_with_one_member_opens_again_whenever_it_is_asked() {
    let host = host();
    members_are(&host, &[NODE]);
    declared(&host);
    fails_on(&host, NODE, 6);
    declared_at(&host, 7);
    assert_eq!(row(&host).since, 7);
    declared_at(&host, 8);
    assert_eq!(row(&host).since, 8, "its node may have read past the first");
}

#[test]
fn opening_a_room_in_the_block_its_last_member_failed_in_can_be_done_again() {
    let host = host();
    declared(&host);
    fails_on(&host, NODE, 6);
    fails_on(&host, OTHER, 16);
    declared_at(&host, 16);
    assert!(failure(&host).is_some(), "the room still says why");
    declared_at(&host, 17);
    assert_eq!(row(&host).since, 17);
}

#[test]
fn a_failure_is_dropped_when_its_room_ends_and_by_new_code() {
    let host = host();
    declared(&host);
    fails_on(&host, NODE, 6);
    let end = Op::Declare {
        room: "plaza".into(),
        declared: None,
    };
    run(&host, at(7).from_program("square", None), end).expect("square ends its room");
    declared_at(&host, 8);
    assert_eq!(failure(&host), None);
    claimed(&host, NODE, 8).expect("a member claims");
    failed(&host, NODE, 8).expect("the leader cannot run the room");
    assert!(failure(&host).is_some());
    let entry = programs_role::Entry {
        program: "square".into(),
        code: BlobId::Sha256([4; 32]),
        params: Vec::new(),
    };
    let answer = programs::Reply::Program {
        height: 9,
        entry: Some(entry),
    };
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_, _| Ok(abi::encode(&answer))),
    );
    assert_eq!(failure(&host), None);
}

#[test]
fn a_commits_code_stays_held_when_whoever_put_it_lets_go() {
    let host = host();
    host.borrow_mut()
        .holders
        .insert(CODE, std::collections::BTreeSet::from(["deploys".into()]));
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    run(
        &host,
        at(8).signed(NODE, None),
        Op::Commit(first_log(&host)),
    )
    .expect("the leader commits");
    let deploys = Env {
        ..MockHost::env("deploys")
    };
    host.exec(deploys).blob_release(CODE);
    let log = committed(&host, 0).commit.log;
    let held = &host.borrow().blobs;
    assert!(held.contains_key(&CODE), "the code a commit ran");
    assert!(held.contains_key(&log), "the commit's log");
}

#[test]
fn a_node_says_why_it_cannot_lead_and_what_no_key_signed_as_carrier_entries() {
    use ::program::Program;
    use abi::carrier::{self, sessions};
    let host = host();
    two_commits(&host);
    let act = |key: [u8; 32], act: sessions::Act| {
        let ctx = host.exec(at(30).signed(key, None));
        host.attempt(|| crate::Sessions::carrier(&ctx, carrier::Act::Sessions(act)))
    };
    let fail = sessions::Act::Fail {
        session: session(),
        code: CODE,
        reason: unled::TOO_LARGE.into(),
        detail: "too large".into(),
    };
    act(NODE, fail).expect("the leader fails through the carrier");
    assert_eq!(
        failure(&host).map(|told| told.reason),
        Some(unled::TOO_LARGE.into())
    );
    proofs_hold(&host, false);
    let unsigned = sessions::Act::Unsigned {
        session: session(),
        commit: 0,
        position: 1,
        input: 0,
    };
    act(OTHER, unsigned).expect("a checker settles through the carrier");
    assert_eq!(
        committed(&host, 0).standing,
        Standing::Unsigned {
            position: 1,
            input: 0
        }
    );
}

fn settles(host: &MockHost, commit: u64) {
    host.borrow_mut().replayed = Some(Root([9; 32]));
    let op = Op::Settle {
        session: session(),
        commit,
        position: 0,
        state: Vec::new(),
    };
    run(host, at(50).signed([9; 32], Some(4)), op).expect("its first tick is forged");
}

fn a_settlement_before(tail: u64) -> (Work, usize) {
    let host = host();
    declared(&host);
    claimed(&host, NODE, 5).expect("a member claims");
    commits(&host, 8, first_log(&host)).expect("the forged commit");
    for height in 9..9 + tail {
        let to = row(&host).tip.next + 9;
        commits(&host, height, played(&host, to, Vec::new())).expect("its leader goes on");
    }
    host.borrow_mut().work = Work::default();
    settles(&host, 0);
    let key = SESSIONS.key(&("square".to_owned(), "plaza".to_owned()));
    let host = host.borrow();
    (host.work, host.state[&key].len())
}

#[test]
fn a_forged_tick_is_settled_for_the_same_work_whatever_number_of_commits_follows_it() {
    assert_eq!(a_settlement_before(500), a_settlement_before(3));
}

fn log_kept(host: &MockHost, index: u64) -> Log {
    let id = committed(host, index).commit.log;
    abi::decode(&host.borrow().blobs[&id].body).expect("the log decodes")
}

fn the_next_is_committed_again(host: &MockHost) -> u64 {
    claimed(host, OTHER, 51).expect("another member leads");
    let next = row(host).redo[0];
    let again = Op::Commit(log_kept(host, next));
    run(host, at(52).signed(OTHER, None), again).expect("it is committed again");
    next
}

fn all_are_committed_again(host: &MockHost) -> Vec<u64> {
    let mut again = Vec::new();
    while !row(host).redo.is_empty() {
        again.push(the_next_is_committed_again(host));
    }
    assert_eq!(row(host).tip.next, 50, "where the first leader ended");
    again
}

fn standings(host: &MockHost) -> Vec<Standing> {
    let commits = 0..row(host).commits;
    commits
        .map(|index| committed(host, index).standing)
        .collect()
}

const FORGED: Standing = Standing::Forged {
    position: 0,
    replayed: Root([9; 32]),
};

#[test]
fn a_forged_tick_found_before_a_voided_run_voids_what_stands_on_both_sides_of_it() {
    use Standing::{Standing as Stands, Voided};
    let host = host();
    five_commits(&host);
    settles(&host, 2);
    assert_eq!([(); 2].map(|()| the_next_is_committed_again(&host)), [2, 3]);
    settles(&host, 1);
    let voided = [
        Stands,
        FORGED,
        FORGED,
        Voided { by: 2 },
        Voided { by: 2 },
        Voided { by: 1 },
        Voided { by: 1 },
    ];
    assert_eq!(standings(&host), voided);
    assert_eq!(row(&host).redo, [1, 5, 4]);
    assert_eq!(all_are_committed_again(&host), [1, 5, 6, 4]);
    assert_eq!(standings(&host)[..7], voided);
    assert_eq!(standings(&host)[7..], [Stands, Stands, Stands, Stands]);
}

#[test]
fn commits_found_forged_from_the_last_to_the_first_are_committed_again_in_order() {
    let host = host();
    five_commits(&host);
    for forged in [4, 3, 0] {
        settles(&host, forged);
    }
    let voided = Standing::Voided { by: 0 };
    let found = [FORGED, voided.clone(), voided, FORGED, FORGED];
    assert_eq!(standings(&host), found);
    assert_eq!(all_are_committed_again(&host), [0, 1, 2, 3, 4]);
}

fn voided_by_an_earlier_build(host: &MockHost, from: u64) {
    let ctx = host.exec(at(50));
    let key = ("square".to_owned(), "plaza".to_owned());
    let first = committed(host, from).commit;
    let present = log_kept(host, from).present;
    let mut row = row(host);
    for index in from..row.commits {
        let standing = match index == from {
            true => FORGED,
            false => Standing::Voided { by: from },
        };
        let voided = Committed {
            standing,
            ..committed(host, index)
        };
        COMMITS.put(&ctx, &(key.clone(), index), &voided);
    }
    row.redo = (from..row.commits).collect();
    row.leader = None;
    row.tip = Tip {
        next: first.from,
        root: first.prev_root,
        present,
    };
    SESSIONS.put(&ctx, &key, &row);
    let walk = crate::upgrade::MOVES[0].name.to_owned();
    store::REACHED.remove(&ctx, &walk);
}

#[test]
fn what_an_earlier_build_voided_one_by_one_is_committed_again_once() {
    for its_walk_ended in [true, false] {
        let host = host();
        five_commits(&host);
        voided_by_an_earlier_build(&host, 2);
        if its_walk_ended {
            moves::walked(|| host.exec(at(50)), crate::upgrade::MOVES);
        }
        assert_eq!(the_next_is_committed_again(&host), 2);
        settles(&host, 1);
        assert_eq!(all_are_committed_again(&host), [1, 5, 3, 4]);
    }
}

#[test]
fn whose_key_leads_is_said_where_a_session_is_read() {
    let queries = <crate::tools::Queries as ::program::tools::Described>::tools();
    let told = |name: &str| {
        let query = queries.iter().find(|query| query.variant == name);
        query.expect("a query sessions answers").description
    };
    assert!(told("Session").contains(
        "leader is a key of valset's members, and halo lists the same computer under another one"
    ));
    assert!(told("Sessions").contains("as session answers it"));
}

fn stands_by_the_trait(host: &MockHost) -> Option<sessions_trait::Status> {
    let Session { program, room } = session();
    let asked = sessions_trait::Query::Session { program, room };
    let answer = sessions_trait::answer::<crate::Sessions>(&host.query(at(1)), asked);
    let sessions_trait::Reply::Session(status) = answer.unwrap();
    status
}

#[test]
fn a_rooms_session_is_told_by_the_trait_until_its_program_ends_it() {
    let host = host();
    assert_eq!(stands_by_the_trait(&host), None);
    declared(&host);
    let waits = sessions_trait::Status {
        declared: declaration(),
        is_led: false,
        is_recovering: false,
        failure: None,
    };
    assert_eq!(stands_by_the_trait(&host), Some(waits.clone()));
    claimed(&host, NODE, 2).unwrap();
    let led = sessions_trait::Status {
        is_led: true,
        ..waits
    };
    assert_eq!(stands_by_the_trait(&host), Some(led));
    let ends = Op::Declare {
        room: "plaza".into(),
        declared: None,
    };
    run(&host, at(3).from_program("square", None), ends).unwrap();
    assert_eq!(stands_by_the_trait(&host), None);
}
