use abi::session::{Failure, Row, Tip, unled};
use arena::{Arena, Court, Lobby, PROGRAM, Query, Reply};
use program::{MockHost, Program};
use sessions_contract as sessions;

const ROLE: &str = "sessions";

fn row(leader: Option<Vec<u8>>, redo: Vec<u64>) -> Row {
    Row {
        declared: arena::CADENCE,
        leader,
        since: 9,
        commits: 1,
        tip: Tip {
            next: 1,
            root: abi::Root([5; 32]),
            present: Vec::new(),
        },
        redo,
        ended: false,
    }
}

fn asked(query: Query, row: Row, failure: Option<Failure>) -> Reply {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        ROLE.into(),
        Box::new(move |_, asked| {
            let reply = match abi::decode::<sessions::Query>(asked).unwrap() {
                sessions::Query::Session(_) => sessions::Reply::Session(Some(row.clone())),
                sessions::Query::Failure(_) => sessions::Reply::Failure(failure.clone()),
                other => panic!("the court asked {other:?}"),
            };
            Ok(abi::encode(&reply))
        }),
    );
    let mut env = MockHost::env(PROGRAM);
    env.roles = MockHost::roles_with(abi::role::SESSIONS, ROLE);
    Arena::query(&host.query(env), query).unwrap()
}

fn failure() -> Failure {
    Failure {
        code: abi::BlobId::Sha256([3; 32]),
        by: vec![7; 32],
        height: 9,
        reason: unled::CODE_MISSING.into(),
        detail: "no such blob".into(),
    }
}

fn court(row: Row) -> Court {
    match asked(Query::Court, row, Some(failure())) {
        Reply::Court(court) => court,
        other => panic!("not where the court stands: {other:?}"),
    }
}

#[test]
fn the_court_reads_who_leads_and_what_is_still_replayed() {
    let led = Some(vec![7; 32]);
    assert_eq!(court(row(None, vec![])), Court::Opening);
    assert_eq!(court(row(None, vec![0])), Court::Recovering);
    assert_eq!(court(row(led.clone(), vec![])), Court::Ready);
    assert_eq!(court(row(led, vec![0])), Court::Recovering);
}

#[test]
fn the_lobby_says_why_nobody_leads_as_the_sessions_role_keeps_it() {
    for failure in [None, Some(failure())] {
        let Reply::Lobby(lobby) = asked(Query::Lobby, row(None, vec![]), failure.clone()) else {
            panic!("not the lobby")
        };
        let court = Court::Opening;
        assert_eq!(lobby, Lobby { court, failure });
    }
}
