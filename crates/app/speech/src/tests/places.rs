//! The place a call made from a direct room is written at, its session's own, beside the real
//! conversations on one chain: who posts and reads there, who hears it, and what it is called.
use conversations::{Address, Hearing, Level};

use super::*;

fn says(world: &World, key: &[u8], message_id: &str, thread: Option<u64>) -> Result<(), Error> {
    let post = conversations::Op::PostText {
        at: Address::in_thread(crate::told::place("talk"), thread),
        message_id: message_id.into(),
        text: "is the release out?".into(),
    };
    let by = Origin::Signed(key.to_vec());
    let posted = world.chain.submit(by, conversations::PROGRAM, &post);
    posted.map(|_| ())
}

fn reads(world: &World, key: &[u8], message_id: &str) -> Option<u64> {
    let asked = conversations::Query::MessageById {
        message_id: message_id.into(),
    };
    let by = Origin::Signed(key.to_vec());
    match (world.chain).query_as(by, conversations::PROGRAM, &asked) {
        Ok(conversations::Reply::Message(row)) => row.map(|row| row.seq),
        _ => None,
    }
}

#[test]
fn the_two_of_a_call_alone_write_and_read_at_its_sessions_place_and_do_so_after_it_ended() {
    let world = world();
    assert!(says(&world, EDDY, "early", None).is_err(), "no such call");
    world.open(EDDY, "talk", None).unwrap();
    says(&world, EDDY, "header", None).unwrap();
    let root = reads(&world, CHIEF, "header");
    assert!(root.is_some(), "the agent reads what it is asked");
    says(&world, EDDY, "ask", root).unwrap();
    assert!(says(&world, STRANGER, "stranger", root).is_err());
    assert_eq!(reads(&world, STRANGER, "ask"), None);
    let close = Op::Close {
        session: "talk".into(),
    };
    world.send(EDDY, &close).unwrap();
    says(&world, CHIEF, "late", root).unwrap();
    assert!(reads(&world, EDDY, "late").is_some());
}

#[test]
fn the_agent_of_a_call_hears_what_is_written_at_its_place_without_a_tag() {
    let world = world();
    world.open(EDDY, "talk", None).unwrap();
    let asked = conversations::Query::Hearing {
        resource: crate::told::place("talk"),
    };
    let hearing: conversations::Reply =
        (world.chain).query(conversations::PROGRAM, &asked).unwrap();
    let by_its_agent = Hearing {
        owner: Some(world.chief),
        level: Level::All,
    };
    assert_eq!(
        hearing,
        conversations::Reply::Hearing(Some(by_its_agent)),
        "as speech registered it"
    );
}

#[test]
fn a_session_is_called_by_who_talks_with_whom_in_the_room_it_was_called_from() {
    let world = world();
    world.open(EDDY, "talk", None).unwrap();
    let asked = Query::Label {
        kind: crate::told::SESSION.into(),
        id: "talk".into(),
    };
    let Reply::Label(Some(named)) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Label names a session");
    };
    assert_eq!(named.title, "Voice call between Eddy and Chief");
    assert_eq!(named.path, ["dm-17-18", "talk"]);
    let elsewhere = vec!["dm-1-2".to_owned(), "talk".to_owned()];
    let paths = [elsewhere.clone(), named.path.clone()];
    let labels = conformance::labels::read_by::<Speech>(&paths, 3, |body| {
        world.chain.query_bytes(PROGRAM, body)
    });
    assert_eq!(labels, [(elsewhere, None), (named.path, Some(named.title))]);
}
