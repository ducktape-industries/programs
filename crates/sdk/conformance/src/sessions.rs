//! The sessions role: a program declares its room's session, one member node at a time leads it and
//! commits each period's log, and anyone settles a tick the kernel runs to another root than its
//! node signed. A node acts and reads as `abi::carrier::sessions`. [`run`] checks every rule below.

use abi::carrier::sessions::{Act, Answer, Read};
use abi::session::{
    Committed, Declared, Event, Input, Log, Row, Sent, Session, Standing, Tick, inputs_leaf,
    merkle, root_leaf, state_root,
};
use abi::{AccountNumber, BlobId, Root, Scheme, carrier};
use program::within::Sealed;
use program::{Env, Error, MockHost, Origin, Program};
use programs_contract as programs;

use crate::{carried, env, execute, seat_validators};

pub trait Fixture {
    type Program: Program;

    // a founded host; the suite answers for its validators, identity and programs roles
    fn host(&self) -> MockHost;
}

pub fn run(fixture: &impl Fixture) {
    only_a_program_declares_a_session(fixture);
    a_session_its_program_ended_or_left_reads_ended_and_no_node_claims_it(fixture);
    one_member_node_leads_at_a_time(fixture);
    a_leader_two_periods_silent_is_followed_by_another(fixture);
    a_commit_moves_the_tip_and_keeps_its_log(fixture);
    a_log_that_does_not_go_on_from_the_tip_is_refused(fixture);
    an_honest_tick_is_not_settled(fixture);
    a_forged_tick_voids_its_commit_and_those_after(fixture);
    a_voided_range_is_committed_again_with_its_same_inputs(fixture);
    a_listing_goes_on_after_the_last_it_answered(fixture);
}

type State = Vec<(Vec<u8>, Vec<u8>)>;
type Step = fn(&MockHost);

const TOWN: &str = "town";
const PLAZA: &str = "plaza";
const EVERY: u64 = 10;
const LEADER: u8 = 1;
const SECOND: u8 = 2;
const STRANGER: u8 = 9;
const PLAYER: AccountNumber = 5;
const CODE: BlobId = BlobId::Sha256([3; 32]);
const FORGED: Root = Root([9; 32]);

fn program() -> String {
    abi::role::SESSIONS.to_owned()
}

fn node(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn players_key() -> Vec<u8> {
    b"the player's key".to_vec()
}

fn session() -> Session {
    in_room(PLAZA)
}

fn in_room(room: &str) -> Session {
    Session {
        program: TOWN.into(),
        room: room.into(),
    }
}

fn declaration() -> Declared {
    Declared {
        tick_micros: 1000,
        commit_every: EVERY,
    }
}

fn founded<F: Fixture>(fixture: &F) -> MockHost {
    use identity_contract::{Acting, Query, Reply};
    let host = fixture.host();
    seat_validators(&host, vec![node(LEADER), node(SECOND)]);
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::IDENTITY),
        Box::new(|_, asked| match abi::decode(asked) {
            Ok(Query::Acts { account, key }) => {
                let acting = match account {
                    PLAYER if key == players_key() => Acting::Now,
                    _ => Acting::Never,
                };
                Ok(abi::encode(&Reply::Acts(acting)))
            }
            other => panic!("sessions: identity is asked until when a key acts, not {other:?}"),
        }),
    );
    let code = abi::Blob {
        kind: "program".into(),
        body: TOWN.into(),
    };
    host.borrow_mut().blobs.insert(CODE, code);
    town_runs(&host, true);
    host
}

fn town_runs(host: &MockHost, runs: bool) {
    let running: Vec<programs::Entry> = runs
        .then(|| programs::Entry {
            program: TOWN.into(),
            code: CODE,
            params: Vec::new(),
        })
        .into_iter()
        .collect();
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |asker, asked| {
            let reply = match abi::decode(asked) {
                Ok(programs::Query::Program(name)) => programs::Reply::Program {
                    height: asker.height,
                    entry: running.iter().find(|entry| entry.program == name).cloned(),
                },
                Ok(programs::Query::At(_)) => programs::Reply::Programs(running.clone()),
                other => panic!("sessions: programs is asked what runs, not {other:?}"),
            };
            Ok(abi::encode(&reply))
        }),
    );
}

// town with its plaza declared, and led from block 5 on
fn led<F: Fixture>(fixture: &F) -> MockHost {
    let host = founded(fixture);
    declare::<F>(&host, PLAZA, Some(declaration()));
    claim::<F>(&host, LEADER, 5).expect("sessions: a member claims a session no one leads");
    host
}

fn from_node(by: u8, height: u64) -> Env {
    env(&program(), height, Origin::Signed(node(by)), None)
}

fn declare<F: Fixture>(host: &MockHost, room: &str, declared: Option<Declared>) {
    let from = env(&program(), 1, Origin::Program(TOWN.into()), None);
    let op = Sealed::of::<sessions_trait::Op>(&sessions_trait::Op::Declare {
        room: room.into(),
        declared,
    });
    host.attempt(|| execute::<F::Program>(host, from, &op))
        .unwrap_or_else(|e| panic!("sessions: a program declares its own room: {e:?}"));
}

fn act<F: Fixture>(host: &MockHost, by: u8, height: u64, act: Act) -> Result<(), Error> {
    let act = carrier::Act::Sessions(act);
    let from = from_node(by, height);
    F::Program::carrier_access(&host.query(from.clone()), &act)
        .unwrap_or_else(|e| panic!("sessions: what {act:?} needs is answered: {e:?}"));
    host.attempt(|| F::Program::carrier(&host.exec(from), act))
}

fn claim<F: Fixture>(host: &MockHost, by: u8, height: u64) -> Result<(), Error> {
    act::<F>(host, by, height, Act::Claim(session()))
}

fn commit<F: Fixture>(host: &MockHost, by: u8, height: u64, log: Log) -> Result<(), Error> {
    act::<F>(host, by, height, Act::Commit(log))
}

fn read<F: Fixture>(host: &MockHost, read: Read) -> Answer {
    let asked = carrier::Read::Sessions(read.clone());
    match carried::<F::Program>(host, from_node(LEADER, 1), asked) {
        Ok(carrier::Answer::Sessions(answer)) => answer,
        other => panic!("sessions: {read:?} is answered by sessions' answer, not {other:?}"),
    }
}

fn listed<F: Fixture>(host: &MockHost, after: Option<Session>, limit: u32) -> Vec<(Session, Row)> {
    match read::<F>(host, Read::Sessions { after, limit }) {
        Answer::Sessions(rows) => rows,
        other => panic!("sessions: Sessions is answered by Sessions, not {other:?}"),
    }
}

fn row<F: Fixture>(host: &MockHost) -> Row {
    let rows = listed::<F>(host, None, 8);
    let plaza = rows.into_iter().find(|(listed, _)| *listed == session());
    plaza.expect("sessions: a declared session is listed").1
}

fn commits<F: Fixture>(host: &MockHost, after: Option<u64>, limit: u32) -> Vec<(u64, Committed)> {
    let asked = Read::Commits {
        session: session(),
        after,
        limit,
    };
    match read::<F>(host, asked) {
        Answer::Commits(commits) => commits,
        other => panic!("sessions: Commits is answered by Commits, not {other:?}"),
    }
}

fn standings<F: Fixture>(host: &MockHost) -> Vec<Standing> {
    let kept = commits::<F>(host, None, 8);
    kept.into_iter().map(|(_, kept)| kept.standing).collect()
}

fn state(moves: u8) -> State {
    match moves {
        0 => Vec::new(),
        _ => vec![(b"pos/5".to_vec(), vec![moves])],
    }
}

fn root(host: &MockHost, moves: u8) -> Root {
    let ctx = host.query(from_node(LEADER, 1));
    let entries = state(moves);
    state_root(
        entries.iter().map(|(key, value)| (key, value)),
        &mut |bytes: &[u8]| ctx.sha256(bytes.to_vec()),
    )
}

fn joined() -> Input {
    Input {
        account: PLAYER,
        event: Event::Joined,
    }
}

fn moved(seq: u64) -> Input {
    Input {
        account: PLAYER,
        event: Event::Sent(Sent {
            seq,
            body: vec![1],
            scheme: Scheme::Ed25519,
            key: players_key(),
            proof: vec![2; 64],
        }),
    }
}

fn first_log(host: &MockHost) -> Log {
    Log {
        session: session(),
        code: CODE,
        from: 0,
        to: 9,
        snapshot: state(0),
        present: Vec::new(),
        ticks: vec![
            Tick {
                tick: 2,
                inputs: vec![joined(), moved(0)],
                root: root(host, 1),
            },
            Tick {
                tick: 6,
                inputs: vec![moved(1)],
                root: root(host, 2),
            },
        ],
    }
}

fn second_log(host: &MockHost) -> Log {
    Log {
        from: 10,
        to: 19,
        snapshot: state(2),
        present: vec![PLAYER],
        ticks: vec![Tick {
            tick: 12,
            inputs: vec![moved(2)],
            root: root(host, 3),
        }],
        ..first_log(host)
    }
}

fn committed_twice<F: Fixture>(fixture: &F) -> MockHost {
    let host = led(fixture);
    for (height, log) in [(8, first_log(&host)), (18, second_log(&host))] {
        commit::<F>(&host, LEADER, height, log)
            .unwrap_or_else(|e| panic!("sessions: its leader commits at {height}: {e:?}"));
    }
    host
}

// anyone settles the second tick of the first commit, which the kernel runs to `replayed`
fn settle<F: Fixture>(host: &MockHost, replayed: Root) -> Result<(), Error> {
    host.borrow_mut().replayed = Some(replayed);
    let settled = Act::Settle {
        session: session(),
        commit: 0,
        position: 1,
        state: state(1),
    };
    act::<F>(host, STRANGER, 30, settled)
}

pub fn only_a_program_declares_a_session<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    let op = Sealed::of::<sessions_trait::Op>(&sessions_trait::Op::Declare {
        room: PLAZA.into(),
        declared: Some(declaration()),
    });
    let signed = from_node(LEADER, 1);
    host.attempt(|| execute::<F::Program>(&host, signed, &op))
        .expect_err("sessions: a signed frame declares no program's room");
    assert!(listed::<F>(&host, None, 8).is_empty());
    declare::<F>(&host, PLAZA, Some(declaration()));
    let row = row::<F>(&host);
    assert_eq!(row.declared, declaration());
    assert_eq!((row.leader, row.commits, row.ended), (None, 0, false));
    assert_eq!(
        (row.tip.next, row.tip.root),
        (0, root(&host, 0)),
        "sessions: a new session starts at tick 0 from an empty state"
    );
}

pub fn a_session_its_program_ended_or_left_reads_ended_and_no_node_claims_it<F: Fixture>(
    fixture: &F,
) {
    let ends: [(&str, Step); 2] = [
        ("its program ended", |host| declare::<F>(host, PLAZA, None)),
        ("whose program no longer runs", |host| {
            town_runs(host, false)
        }),
    ];
    for (what, end) in ends {
        let host = founded(fixture);
        declare::<F>(&host, PLAZA, Some(declaration()));
        end(&host);
        assert!(
            row::<F>(&host).ended,
            "sessions: a session {what} reads ended"
        );
        let claimed = claim::<F>(&host, LEADER, 5);
        assert!(
            claimed.is_err(),
            "sessions: no node claims a session {what}"
        );
    }
}

pub fn one_member_node_leads_at_a_time<F: Fixture>(fixture: &F) {
    let host = founded(fixture);
    declare::<F>(&host, PLAZA, Some(declaration()));
    claim::<F>(&host, STRANGER, 5).expect_err("sessions: only a member node leads");
    assert_eq!(row::<F>(&host).leader, None);
    claim::<F>(&host, LEADER, 5).expect("sessions: a member claims a session no one leads");
    let led = row::<F>(&host);
    assert_eq!((led.leader, led.since), (Some(node(LEADER)), 5));
    claim::<F>(&host, SECOND, 6).expect_err("sessions: another node leads it");
    let release = || Act::Release(session());
    act::<F>(&host, SECOND, 6, release()).expect_err("sessions: only its leader releases it");
    act::<F>(&host, LEADER, 6, release()).expect("sessions: its leader releases it");
    assert_eq!(row::<F>(&host).leader, None);
    claim::<F>(&host, SECOND, 7).expect("sessions: a released session is any member's");
    assert_eq!(row::<F>(&host).leader, Some(node(SECOND)));
}

pub fn a_leader_two_periods_silent_is_followed_by_another<F: Fixture>(fixture: &F) {
    let host = led(fixture);
    let deadline = 5 + 2 * EVERY;
    claim::<F>(&host, SECOND, deadline)
        .expect_err("sessions: a leader keeps its session for two periods with no commit");
    claim::<F>(&host, SECOND, deadline + 1)
        .expect("sessions: past them another member claims it, as nodes count on");
    assert_eq!(row::<F>(&host).leader, Some(node(SECOND)));
}

pub fn a_commit_moves_the_tip_and_keeps_its_log<F: Fixture>(fixture: &F) {
    let host = led(fixture);
    let log = first_log(&host);
    commit::<F>(&host, LEADER, 8, log.clone()).expect("sessions: its leader commits a period");
    let row = row::<F>(&host);
    assert_eq!((row.commits, row.since), (1, 8));
    assert_eq!(
        (row.tip.next, row.tip.root, row.tip.present),
        (10, root(&host, 2), vec![PLAYER]),
        "sessions: the tip is where the log ends, and who is in the room there"
    );
    let kept = commits::<F>(&host, None, 8);
    let [(0, kept)] = kept.as_slice() else {
        panic!("sessions: the first commit is number 0, not {kept:?}");
    };
    assert_eq!((kept.by.clone(), kept.height), (node(LEADER), 8));
    assert_eq!(kept.standing, Standing::Standing);
    let ctx = host.query(from_node(LEADER, 1));
    let mut hash = |bytes: &[u8]| ctx.sha256(bytes.to_vec());
    let (mut inputs, mut roots) = (Vec::new(), Vec::new());
    for tick in &log.ticks {
        inputs.push(inputs_leaf(tick.tick, &tick.inputs, &mut hash));
        roots.push(root_leaf(tick.tick, &tick.root, &mut hash));
    }
    let said = &kept.commit;
    assert_eq!((said.from, said.to, said.code), (0, 9, CODE));
    assert_eq!(
        (said.prev_root, said.end_root),
        (root(&host, 0), root(&host, 2))
    );
    assert_eq!(
        (said.inputs_root.0, said.roots_root.0),
        (
            merkle::root(&inputs, &mut hash),
            merkle::root(&roots, &mut hash)
        ),
        "sessions: the roots over the log's inputs and over its ticks' roots"
    );
    let blob = ctx
        .blob_get(said.log)
        .expect("sessions: the commit names its log's blob");
    assert_eq!(
        abi::decode(&blob.body).ok(),
        Some(log),
        "sessions: the blob is the log, which nodes check it by"
    );
}

pub fn a_log_that_does_not_go_on_from_the_tip_is_refused<F: Fixture>(fixture: &F) {
    let host = led(fixture);
    let before = row::<F>(&host);
    let log = first_log(&host);
    let mut anothers = log.clone();
    anothers.ticks[1].inputs[0].account = PLAYER + 1;
    let another_code = BlobId::Sha256([4; 32]);
    for (what, log) in [
        (
            "starts past the tip",
            Log {
                from: 1,
                ..log.clone()
            },
        ),
        (
            "starts from another state",
            Log {
                snapshot: state(1),
                ..log.clone()
            },
        ),
        (
            "starts with someone present",
            Log {
                present: vec![PLAYER],
                ..log.clone()
            },
        ),
        (
            "has a tick past its end",
            Log {
                to: 4,
                ..log.clone()
            },
        ),
        (
            "ran other code",
            Log {
                code: another_code,
                ..log.clone()
            },
        ),
        ("has an input whose key is not its account's", anothers),
    ] {
        let refused = commit::<F>(&host, LEADER, 8, log);
        assert!(refused.is_err(), "sessions: a log that {what} is refused");
    }
    commit::<F>(&host, SECOND, 8, log.clone())
        .expect_err("sessions: only the node leading a session commits to it");
    assert_eq!(
        row::<F>(&host),
        before,
        "sessions: a refused one moves nothing"
    );
    commit::<F>(&host, LEADER, 8, log).expect("sessions: the log itself is taken");
}

pub fn an_honest_tick_is_not_settled<F: Fixture>(fixture: &F) {
    let host = committed_twice(fixture);
    settle::<F>(&host, root(&host, 2))
        .expect_err("sessions: the kernel runs the tick to the root its node signed");
    assert_eq!(
        standings::<F>(&host),
        [Standing::Standing, Standing::Standing]
    );
}

pub fn a_forged_tick_voids_its_commit_and_those_after<F: Fixture>(fixture: &F) {
    let host = committed_twice(fixture);
    settle::<F>(&host, FORGED).expect("sessions: the kernel runs the tick to another root");
    let forged = Standing::Forged {
        position: 1,
        replayed: FORGED,
    };
    assert_eq!(standings::<F>(&host), [forged, Standing::Voided { by: 0 }]);
    let row = row::<F>(&host);
    assert_eq!(row.leader, None, "sessions: the forger leads it no longer");
    assert_eq!(
        row.redo.first(),
        Some(&0),
        "sessions: the first of them is the one committed again next, as nodes count on"
    );
    assert_eq!(
        (row.tip.next, row.tip.root, row.tip.present),
        (0, root(&host, 0), Vec::new()),
        "sessions: the tip is where the forged commit started"
    );
}

pub fn a_voided_range_is_committed_again_with_its_same_inputs<F: Fixture>(fixture: &F) {
    let host = committed_twice(fixture);
    settle::<F>(&host, FORGED).expect("sessions: the tick is settled");
    claim::<F>(&host, SECOND, 31).expect("sessions: another member leads on");
    let mut again = first_log(&host);
    again.ticks[1].root = FORGED;
    let mut changed = again.clone();
    changed.ticks[1].inputs = vec![moved(9)];
    commit::<F>(&host, SECOND, 32, changed)
        .expect_err("sessions: what players sent is not the next leader's to change");
    commit::<F>(&host, SECOND, 32, again).expect("sessions: the same inputs, run as they do");
    let row = row::<F>(&host);
    assert_eq!((row.redo, row.commits), (vec![1], 3));
    assert_eq!((row.tip.next, row.tip.root), (10, FORGED));
}

pub fn a_listing_goes_on_after_the_last_it_answered<F: Fixture>(fixture: &F) {
    let host = committed_twice(fixture);
    for room in ["square", "arcade"] {
        declare::<F>(&host, room, Some(declaration()));
    }
    let names = |rows: Vec<(Session, Row)>| -> Vec<Session> {
        rows.into_iter().map(|(session, _)| session).collect()
    };
    let whole = names(listed::<F>(&host, None, 8));
    assert_eq!(whole, ["arcade", PLAZA, "square"].map(in_room));
    let page = names(listed::<F>(&host, None, 2));
    assert_eq!(page, whole[..2]);
    let rest = names(listed::<F>(&host, page.last().cloned(), 2));
    assert_eq!(rest, whole[2..]);
    let both = commits::<F>(&host, None, 8);
    assert_eq!(both.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(commits::<F>(&host, None, 1), both[..1]);
    assert_eq!(commits::<F>(&host, Some(0), 1), both[1..]);
    assert!(commits::<F>(&host, Some(1), 1).is_empty());
}
