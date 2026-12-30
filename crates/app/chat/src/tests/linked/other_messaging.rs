//! Chat where another program than conversations keeps what is said in its rooms: a post there seats
//! its author and goes over the room's link, what comes from the other side is said there as its
//! author's, a room's owner deletes, and every write that chat refuses is undone. No room is sealed.
use ::other_messaging::{Board, took};
use messaging_trait::{Brought, Op as Messaging, Post, Query as Asks, Reply as Answers, Said};

use super::*;

const BOARD: &str = "board";

fn beside_a_board() -> MockChain {
    let mut chain = chain();
    chain.seat::<Board>(BOARD);
    chain.register(BOARD, 910);
    chain.give_role(messaging_trait::NAME, BOARD);
    chain
}

fn say(chain: &MockChain, key: &[u8], channel: &str, id: &str) -> Result<(), Error> {
    let post = Messaging::Post(Post {
        at: Address::of(room(channel)),
        message_id: id.into(),
        said: Said::typed("hello"),
        author: None,
    });
    let said = chain.submit(signed(key), BOARD, &Sealed::of::<Messaging>(&post));
    said.map(drop)
}

fn standing(chain: &MockChain, id: &str) -> Option<messaging_trait::Message> {
    let asked = Asks::Message {
        message_id: id.into(),
        reader: None,
    };
    match (chain.query(BOARD, &Sealed::of::<Messaging>(&asked))).unwrap() {
        Answers::Message(message) => message,
        other => panic!("Message answers one: {other:?}"),
    }
}

fn brought(chain: &MockChain) -> Vec<Brought> {
    let took = took(chain, BOARD).into_iter().filter_map(|op| match op {
        Messaging::Bring { brought, .. } => Some(brought),
        _ => None,
    });
    took.collect()
}

#[test]
fn a_post_seats_its_author_and_goes_over_the_rooms_link() {
    let chain = beside_a_board();
    assert!(!seated(&chain, "general", 2));
    say(&chain, BO, "general", "a1").unwrap();
    assert!(seated(&chain, "general", 2));
    let writes: Vec<Wire> = outbound(&chain).iter().map(sent).collect();
    let post = Wire::Post {
        room: "lobby".into(),
        message_id: "a1".into(),
        thread: None,
        blocks: conversations::parse_message("hello"),
        files: Vec::new(),
    };
    assert_eq!(writes, [post]);
}

#[test]
fn what_the_peer_writes_is_said_there_as_its_authors_and_sent_nowhere() {
    let chain = beside_a_board();
    afar(&chain, CHIEF, &peer_post("b1", "from the lobby", None)).unwrap();
    let id = copy_id(LINK, "b1");
    let here = standing(&chain, &id).unwrap();
    assert_eq!(here.author, Principal::Account(CHIEF));
    let named = || Named::There("b1".into());
    let edit = Wire::Edit {
        room: "general".into(),
        message: named(),
        blocks: conversations::parse_message("edited there"),
        base_rev: None,
        files: Vec::new(),
    };
    assert_eq!(code_of(afar(&chain, DEV, &edit)), code::UNAUTHORIZED);
    afar(&chain, CHIEF, &edit).unwrap();
    let edited = standing(&chain, &id).unwrap();
    assert_eq!(edited.blocks, conversations::parse_message("edited there"));
    let react = Wire::React {
        room: "general".into(),
        message: named(),
        emoji: "👍".into(),
        on: true,
    };
    afar(&chain, DEV, &react).unwrap();
    let delete = Wire::Delete {
        room: "general".into(),
        message: named(),
    };
    afar(&chain, CHIEF, &delete).unwrap();
    assert!(standing(&chain, &id).unwrap().deleted);
    let kinds: Vec<_> = brought(&chain).iter().map(std::mem::discriminant).collect();
    let message_id = || id.clone();
    let expected = [
        Brought::Post {
            thread: None,
            message_id: message_id(),
            said: Said::typed(""),
        },
        Brought::Edit {
            message_id: message_id(),
            blocks: Vec::new(),
        },
        Brought::React {
            message_id: message_id(),
            emoji: "👍".into(),
            on: true,
        },
        Brought::Delete {
            message_id: message_id(),
        },
    ];
    let expected: Vec<_> = expected.iter().map(std::mem::discriminant).collect();
    assert_eq!(kinds, expected);
    assert!(outbound(&chain).is_empty(), "it is not sent back");
}

#[test]
fn a_post_chat_refuses_is_not_said() {
    let chain = beside_a_board();
    let as_from_afar = copy_id(LINK, "b1");
    assert!(say(&chain, ADA, "general", &as_from_afar).is_err());
    assert!(standing(&chain, &as_from_afar).is_none());
}

#[test]
fn a_room_owner_deletes_anothers_message_and_a_joined_line_is_its_joiners() {
    let chain = beside_a_board();
    let join = Op::Join {
        channel_id: "general".into(),
        joined: true,
    };
    chain.submit(signed(BO), crate::PROGRAM, &join).unwrap();
    let posts = ::other_messaging::posts(&chain, BOARD);
    let joiner = posts.last().and_then(|line| line.author.clone());
    assert_eq!(joiner, Some(Principal::Account(2)));
    say(&chain, BO, "general", "a1").unwrap();
    let delete = Op::DeleteMessage {
        channel_id: "general".into(),
        seq: standing(&chain, "a1").unwrap().seq,
    };
    let by_another = chain.submit(signed(BO), crate::PROGRAM, &delete);
    assert_eq!(code_of(by_another), code::UNAUTHORIZED);
    assert!(!standing(&chain, "a1").unwrap().deleted);
    chain.submit(signed(ADA), crate::PROGRAM, &delete).unwrap();
    assert!(standing(&chain, "a1").unwrap().deleted);
}

#[test]
fn a_direct_room_between_two_people_takes_what_they_write_in_the_clear() {
    let chain = beside_a_board();
    let dm = Op::CreateDmChannel {
        counterpart: 2,
        name: "dm".into(),
    };
    chain.submit(signed(ADA), crate::PROGRAM, &dm).unwrap();
    let dm = crate::dm_channel_id(1, 2);
    say(&chain, BO, &dm, "d1").unwrap();
    assert!(standing(&chain, "d1").is_some());
}
