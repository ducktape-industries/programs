use abi::session::{Call, Event, Input, Sent};
use identity_contract::mock::HostIdentity as _;
use program::{Env, MockHost, Principal, Program, code};
use town::{
    Facing, Intent, Player, Position, Town, Vector, decode_player, encode_intent, model::*,
    player_key,
};

fn env(account: u64) -> Env {
    Env {
        sender: Some(Principal::Account(account)),
        ..MockHost::env(town::PROGRAM).root()
    }
}

fn call(account: u64, tick: u64, event: Event) -> Call {
    Call {
        tick,
        input: Input { account, event },
    }
}

fn run(host: &MockHost, call: Call) -> Result<(), program::Error> {
    host.attempt(|| Town::session(&host.exec(env(call.input.account)), call))
}

fn intent(x: i8, y: i8, facing: Option<Facing>) -> Intent {
    Intent {
        vector: Vector { x, y },
        facing,
    }
}

fn sent(seq: u64, input: Intent) -> Event {
    Event::Sent(Sent {
        scheme: abi::Scheme::Ed25519,
        key: vec![7; 32],
        seq,
        body: encode_intent(input).unwrap(),
        proof: Vec::new(),
    })
}

fn player(host: &MockHost, account: u64) -> Player {
    let key = player_key(account);
    let bytes = host.query(env(account)).get(&key).unwrap();
    decode_player(&key, &bytes).unwrap()
}

#[test]
fn real_program_entry_joins_walks_stops_and_leaves() {
    let host = MockHost::default();
    run(&host, call(98, 0, Event::Joined)).unwrap();
    assert!(player(&host, 98).present);
    let right = intent(1, 0, Some(Facing::Right));
    run(&host, call(98, 10, sent(1, right))).unwrap();
    run(&host, call(98, 20, sent(2, Intent::STOP))).unwrap();
    assert_eq!(
        player(&host, 98).anchor.x,
        Position::SPAWN.x + 10 * AXIAL_PER_TICK
    );
    run(&host, call(98, 30, Event::Left)).unwrap();
    assert!(host.borrow().state.is_empty());
    assert!(host.take_emissions().is_empty());
    assert!(host.take_calls().is_empty());
}

#[test]
fn sender_mismatch_missing_root_and_foreign_are_refused_before_any_write() {
    let host = MockHost::default();
    for sender in [None, Some(Principal::Account(21)), Some(Principal::Root)] {
        let mut e = env(98);
        e.sender = sender;
        let error = host
            .attempt(|| Town::session(&host.exec(e), call(98, 0, Event::Joined)))
            .unwrap_err();
        assert_eq!(error.code, code::UNAUTHORIZED);
    }
    assert!(host.borrow().state.is_empty());
}

#[test]
fn two_players_keep_disjoint_rows_and_only_input_account_moves() {
    let host = MockHost::default();
    for account in [21, 98] {
        run(&host, call(account, 0, Event::Joined)).unwrap();
    }
    let peer = player(&host, 21);
    run(&host, call(98, 1, sent(1, intent(1, -1, Some(Facing::Up))))).unwrap();
    run(&host, call(98, 1001, sent(2, Intent::STOP))).unwrap();
    assert_eq!(player(&host, 21), peer);
    assert_eq!(
        player(&host, 98).anchor.x,
        Position::SPAWN.x + 1000 * DIAGONAL_PER_TICK
    );
    assert_eq!(host.borrow().state.len(), 4, "a row and a number each");
}

#[test]
fn malformed_input_and_stale_input_preserve_all_state() {
    let host = MockHost::default();
    run(&host, call(98, 0, Event::Joined)).unwrap();
    run(
        &host,
        call(98, 10, sent(1, intent(1, 0, Some(Facing::Right)))),
    )
    .unwrap();
    let before = host.borrow().state.clone();
    for body in [vec![], vec![9], vec![0, 2, 0, 1, 2], vec![0; 4096]] {
        let event = Event::Sent(Sent {
            scheme: abi::Scheme::Ed25519,
            key: vec![7; 32],
            seq: 2,
            body,
            proof: Vec::new(),
        });
        assert_eq!(
            run(&host, call(98, 20, event)).unwrap_err().code,
            code::INVALID_INPUT
        );
        assert_eq!(host.borrow().state, before);
    }
    assert_eq!(
        run(&host, call(98, 9, Event::Left)).unwrap_err().code,
        code::STALE
    );
    assert_eq!(host.borrow().state, before);
    run(&host, call(98, 20, sent(3, Intent::STOP))).unwrap();
}

#[test]
fn corrupt_or_wrong_account_row_is_not_repaired_by_join() {
    let host = MockHost::default();
    run(&host, call(21, 0, Event::Joined)).unwrap();
    let peer_bytes = host.query(env(21)).get(player_key(21)).unwrap();
    host.exec(env(98)).set(player_key(98), peer_bytes);
    assert_eq!(
        run(&host, call(98, 1, Event::Joined)).unwrap_err().code,
        code::CORRUPT
    );
    host.exec(env(98)).set(player_key(98), vec![0]);
    for event in [Event::Joined, Event::Left, sent(1, Intent::STOP)] {
        assert_eq!(
            run(&host, call(98, 2, event)).unwrap_err().code,
            code::CORRUPT
        );
    }
}

#[test]
fn a_new_stay_starts_at_the_entrance_and_drops_what_an_older_town_kept() {
    let host = MockHost::default();
    let number = [town::wire::RETIRED_SEQUENCES, b"98"].concat();
    host.exec(env(98)).set(number.clone(), vec![0]);
    run(&host, call(98, 0, Event::Joined)).unwrap();
    assert!(host.query(env(98)).get(number).is_none());
    run(
        &host,
        call(98, 1, sent(1, intent(-1, 0, Some(Facing::Left)))),
    )
    .unwrap();
    run(&host, call(98, 11, Event::Left)).unwrap();
    run(&host, call(98, 20, Event::Left)).unwrap();
    assert!(host.borrow().state.is_empty());
    run(&host, call(98, 100, Event::Joined)).unwrap();
    let of_the_stay_before = sent(5, intent(1, 0, Some(Facing::Right)));
    run(&host, call(98, 101, of_the_stay_before)).unwrap();
    let p = player(&host, 98);
    assert_eq!(p.anchor, Position::SPAWN);
    assert_eq!(p.vector, Vector::ZERO);
}

#[test]
fn chain_query_is_configuration_not_session_positions() {
    let host = MockHost::default();
    let town::Reply::Room(room) = Town::query(&host.query(env(98)), town::Query::Room).unwrap();
    assert_eq!(room.program, town::PROGRAM);
    assert_eq!(room.room, town::ROOM);
    assert_eq!(room.tick_micros, 1000);
    assert_eq!(room.commit_every, 60);
    assert!(host.borrow().state.is_empty());
}

#[test]
fn a_player_cannot_send_a_session_call_as_a_chain_op() {
    let host = MockHost::default();
    let bytes = abi::encode(&call(98, 99, Event::Joined));
    assert_eq!(
        host.attempt(|| program::execute::<Town>(&host.exec(env(98)), &bytes))
            .unwrap_err()
            .code,
        code::INVALID_INPUT
    );
    assert!(host.borrow().state.is_empty());
}

#[test]
fn fixed_player_grant_does_not_allow_impersonation_or_server_publish() {
    let grant = program::live::Grant {
        publish: vec![format!("{}/{{account}}", abi::session::INPUT_TRACKS)],
        subscribe: vec![abi::session::STATE_TRACK.into()],
    };
    assert!(grant.publishes("session/input/98", 98));
    assert!(!grant.publishes("session/input/21", 98));
    assert!(!grant.publishes("session/state", 98));
    assert!(grant.subscribes("session/state", 98));
    assert!(!grant.subscribes("session/input/21", 98));
}

#[test]
fn prepare_requires_an_authenticated_local_account_before_declaring() {
    let host = MockHost::default();
    for sender in [None, Some(Principal::Root)] {
        let mut e = MockHost::env(town::PROGRAM);
        e.sender = sender;
        let error = host
            .attempt(|| Town::execute(&host.exec(e), town::Op::Prepare))
            .unwrap_err();
        assert_eq!(error.code, code::UNAUTHORIZED);
    }
    assert!(host.borrow().state.is_empty());
    assert!(host.take_emissions().is_empty());
}

#[test]
fn prepare_without_a_sessions_role_writes_no_partial_player_grant() {
    let host = MockHost::default();
    let mut e = MockHost::env(town::PROGRAM);
    e.roles = MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::SESSIONS)
        .collect();
    let error = host
        .attempt(|| Town::execute(&host.exec(e), town::Op::Prepare))
        .unwrap_err();
    assert_eq!(error.code, code::UNSUPPORTED);
    assert!(host.borrow().state.is_empty());
    assert!(host.take_emissions().is_empty());
}

const TOWN_ACCOUNT: u64 = 900;

fn prepare_env() -> Env {
    let mut env = env(98);
    env.roles = MockHost::roles()
        .iter()
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain(std::iter::once((
            abi::role::SESSIONS.into(),
            sessions::PROGRAM.into(),
        )))
        .collect();
    env
}

fn prepare_hosts() -> (MockHost, MockHost) {
    use identity_contract::{Kind, Profile};
    let town = MockHost::default();
    let sessions = MockHost::default();
    town.identity(vec![Profile {
        number: TOWN_ACCOUNT,
        name: "Town program".into(),
        kind: Kind::System(town::PROGRAM.into()),
    }]);
    town.sibling::<sessions::Sessions>(sessions::PROGRAM, &sessions);
    let running = programs_contract::Reply::Program {
        height: 1,
        entry: Some(programs_contract::Entry {
            program: town::PROGRAM.into(),
            code: abi::BlobId::Sha256([3; 32]),
            params: Vec::new(),
        }),
    };
    sessions.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(move |_, _| Ok(abi::encode(&running))),
    );
    (town, sessions)
}

fn prepare(town: &MockHost) -> Result<(), program::Error> {
    town.attempt(|| Town::execute(&town.exec(prepare_env()), town::Op::Prepare))
}

fn deliver_declaration(town: &MockHost, sessions: &MockHost) {
    let messages = town.take_emissions();
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message.target, sessions::PROGRAM);
    let op: sessions_contract::Op = abi::decode(&message.payload).unwrap();
    assert_eq!(
        op,
        sessions_contract::Op::Declare {
            room: town::ROOM.into(),
            declared: Some(abi::session::Declared {
                tick_micros: 1000,
                commit_every: 60
            }),
        }
    );
    let e = MockHost::env(sessions::PROGRAM).from_program(town::PROGRAM, Some(TOWN_ACCOUNT));
    sessions
        .attempt(|| sessions::Sessions::execute(&sessions.exec(e), op))
        .unwrap();
}

fn session_row(sessions: &MockHost) -> abi::session::Row {
    let query = sessions_contract::Query::Session(abi::session::Session {
        program: town::PROGRAM.into(),
        room: town::ROOM.into(),
    });
    match sessions::Sessions::query(&sessions.query(MockHost::env(sessions::PROGRAM)), query)
        .unwrap()
    {
        sessions_contract::Reply::Session(Some(row)) => row,
        other => panic!("expected Town session, got {other:?}"),
    }
}

#[test]
fn prepare_writes_exact_player_and_leader_grants_and_declares_once() {
    let (town, sessions) = prepare_hosts();
    prepare(&town).unwrap();
    let ctx = town.query(prepare_env());
    let players = ctx
        .record::<program::live::Grant>(b"live/field/*")
        .unwrap()
        .unwrap();
    let leader = ctx
        .record::<program::live::Grant>(b"live/field/900")
        .unwrap()
        .unwrap();
    assert_eq!(players.publish, ["session/input/{account}"]);
    assert_eq!(players.subscribe, ["session/state"]);
    assert_eq!(leader.publish, ["session/state"]);
    assert_eq!(leader.subscribe, ["session/input/*"]);
    assert!(!players.publishes("session/state", 98));
    assert!(!players.publishes("session/input/21", 98));
    assert!(players.publishes("session/input/98", 98));
    assert_eq!(town.borrow().state.len(), 2);
    deliver_declaration(&town, &sessions);
    let row = session_row(&sessions);
    assert_eq!(row.declared.tick_micros, 1000);
    assert_eq!(row.declared.commit_every, 60);
    assert_eq!(row.leader, None);
    let before = town.borrow().state.clone();
    prepare(&town).unwrap();
    assert!(town.take_emissions().is_empty());
    assert_eq!(town.borrow().state, before);
    assert_eq!(session_row(&sessions), row);
}

#[test]
fn repeated_prepare_and_grant_repair_preserve_leader_tip_and_replay_queue() {
    let (town, sessions) = prepare_hosts();
    prepare(&town).unwrap();
    deliver_declaration(&town, &sessions);
    // A non-empty role-owned checkpoint. Town must not interpret or reset it.
    let mut row = session_row(&sessions);
    row.leader = Some(vec![7; 32]);
    row.since = 45;
    row.commits = 9;
    row.tip.next = 9000;
    row.tip.root = abi::Root([8; 32]);
    row.tip.present = vec![21, 98];
    row.redo = vec![9, 10];
    sessions::SESSIONS.put(
        &sessions.exec(MockHost::env(sessions::PROGRAM)),
        &(town::PROGRAM.into(), town::ROOM.into()),
        &row,
    );
    let role_before = sessions.borrow().state.clone();
    prepare(&town).unwrap();
    assert!(town.take_emissions().is_empty());
    assert_eq!(sessions.borrow().state, role_before);
    // Either missing grant must be repaired, without a cached prepared flag.
    for who in [None, Some(TOWN_ACCOUNT)] {
        program::live::revoke(&town.exec(prepare_env()), town::ROOM, who);
        prepare(&town).unwrap();
        deliver_declaration(&town, &sessions);
        assert_eq!(session_row(&sessions), row);
        assert_eq!(sessions.borrow().state, role_before);
        prepare(&town).unwrap();
        assert!(town.take_emissions().is_empty());
    }
}

#[test]
fn preparing_again_a_town_no_node_could_lead_has_the_nodes_try_once_more() {
    let (town, sessions) = prepare_hosts();
    prepare(&town).unwrap();
    deliver_declaration(&town, &sessions);
    let node = [7; 32];
    let mut row = session_row(&sessions);
    row.leader = Some(node.to_vec());
    let key = (town::PROGRAM.into(), town::ROOM.into());
    let role = MockHost::env(sessions::PROGRAM);
    sessions::SESSIONS.put(&sessions.exec(role), &key, &row);
    let fail = sessions_contract::Op::Fail {
        session: abi::session::Session {
            program: town::PROGRAM.into(),
            room: town::ROOM.into(),
        },
        code: abi::BlobId::Sha256([3; 32]),
        reason: abi::session::unled::CODE_MISSING.into(),
        detail: "this network names no such blob".into(),
    };
    let leader = MockHost::env(sessions::PROGRAM).signed(node, None);
    sessions
        .attempt(|| sessions::Sessions::execute(&sessions.exec(leader), fail))
        .unwrap();
    prepare(&town).unwrap();
    let sent = town.take_emissions();
    let sent: Vec<sessions_contract::Op> = (sent.iter())
        .map(|message| abi::decode(&message.payload).unwrap())
        .collect();
    let again = matches!(sent[..], [sessions_contract::Op::Declare { .. }]);
    assert!(again, "{sent:?}");
}

#[test]
fn matching_grants_do_not_suppress_a_missing_role_declaration() {
    let (town, sessions) = prepare_hosts();
    prepare(&town).unwrap();
    // Model a declaration not yet applied. No cached local prepared flag.
    assert_eq!(town.take_emissions().len(), 1);
    prepare(&town).unwrap();
    deliver_declaration(&town, &sessions);
    prepare(&town).unwrap();
    assert!(town.take_emissions().is_empty());
}

#[test]
fn prepare_missing_identity_or_program_account_makes_no_write() {
    let (town, _sessions) = prepare_hosts();
    let mut e = prepare_env();
    e.roles = e
        .roles
        .iter()
        .filter(|(role, _)| *role != abi::role::IDENTITY)
        .collect();
    assert_eq!(
        town.attempt(|| Town::execute(&town.exec(e), town::Op::Prepare))
            .unwrap_err()
            .code,
        code::UNSUPPORTED
    );
    town.identity(Vec::<identity_contract::Profile>::new());
    assert_eq!(prepare(&town).unwrap_err().code, code::NOT_FOUND);
    assert!(town.borrow().state.is_empty());
    assert!(town.take_emissions().is_empty());
}

#[test]
fn unexpected_role_or_identity_replies_fail_closed() {
    let (town, _sessions) = prepare_hosts();
    town.borrow_mut().siblings.insert(
        sessions::PROGRAM.into(),
        Box::new(|_, _| Ok(abi::encode(&sessions_contract::Reply::Commits(Vec::new())))),
    );
    assert_eq!(prepare(&town).unwrap_err().code, code::UNEXPECTED_REPLY);
    assert!(town.borrow().state.is_empty());
    assert!(town.take_emissions().is_empty());
    let (town, _sessions) = prepare_hosts();
    town.borrow_mut().siblings.insert(
        "identity".into(),
        Box::new(|_, _| Ok(abi::encode(&identity_contract::Reply::Profile(None)))),
    );
    assert_eq!(prepare(&town).unwrap_err().code, code::UNEXPECTED_REPLY);
    assert!(town.borrow().state.is_empty());
    assert!(town.take_emissions().is_empty());
}

#[test]
fn corrupt_grants_are_not_silently_repaired_or_followed_by_emission() {
    for who in [None, Some(TOWN_ACCOUNT)] {
        let (town, _sessions) = prepare_hosts();
        town.exec(prepare_env())
            .set(program::live::key(town::ROOM, who), vec![255]);
        let before = town.borrow().state.clone();
        assert!(prepare(&town).is_err());
        assert_eq!(town.borrow().state, before);
        assert!(town.take_emissions().is_empty());
    }
}
