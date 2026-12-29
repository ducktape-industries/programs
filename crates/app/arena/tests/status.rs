use abi::session::{Failure, unled};
use arena::{Arena, Court, Lobby, PROGRAM, Query, Reply};
use program::implements::Called;
use program::{MockHost, Program};
use sessions_trait::{self as sessions, Status};

const ROLE: &str = "sessions";

fn status(is_led: bool, is_recovering: bool, failure: Option<Failure>) -> Status {
    Status {
        declared: arena::CADENCE,
        is_led,
        is_recovering,
        failure,
    }
}

fn asked(query: Query, status: Status) -> Reply {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        ROLE.into(),
        Box::new(move |_, asked| {
            let asked = Called::opened::<sessions::Op, sessions::Query>(asked).unwrap();
            let sessions::Query::Session { program, room } = asked;
            assert_eq!((program.as_str(), room.as_str()), (PROGRAM, arena::ROOM));
            Ok(abi::encode(&sessions::Reply::Session(Some(status.clone()))))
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

fn court(is_led: bool, is_recovering: bool) -> Court {
    match asked(Query::Court, status(is_led, is_recovering, Some(failure()))) {
        Reply::Court(court) => court,
        other => panic!("not where the court stands: {other:?}"),
    }
}

#[test]
fn the_court_reads_who_leads_and_what_is_still_replayed() {
    assert_eq!(court(false, false), Court::Opening);
    assert_eq!(court(false, true), Court::Recovering);
    assert_eq!(court(true, false), Court::Ready);
    assert_eq!(court(true, true), Court::Recovering);
}

#[test]
fn the_lobby_says_why_nobody_leads_as_the_sessions_role_keeps_it() {
    for failure in [None, Some(failure())] {
        let Reply::Lobby(lobby) = asked(Query::Lobby, status(false, false, failure.clone())) else {
            panic!("not the lobby")
        };
        let court = Court::Opening;
        assert_eq!(lobby, Lobby { court, failure });
    }
}
