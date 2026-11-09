mod common;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use common::*;
use program::{Error, ExecCtx, QueryCtx};

const CHAT: &str = "chat";
const FORGE_CHAT: &str = "ducktape-industries/forge-chat";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Room {
    archived: bool,
}

impl store::Kind for Room {
    const KIND: &'static str = "chat.channel";
}

const ROOMS: store::Map<String, store::Owned<Room>> = store::Map::new("channel/");

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum RoomOp {
    Open(String),
    Archive(String),
}

struct Chat;

impl Program for Chat {
    const NAME: &'static str = CHAT;
    type Op = RoomOp;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: RoomOp) -> Result<(), Error> {
        let (id, archived) = match op {
            RoomOp::Open(id) => (id, false),
            RoomOp::Archive(id) => (id, true),
        };
        ROOMS.put(ctx, &id, &Room { archived });
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn sandbox() -> MemorySandbox {
    let mut sandbox = founded();
    sandbox
        .chain
        .seat::<ownership::Ownership>(ownership::PROGRAM);
    sandbox
        .chain
        .seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    sandbox.chain.seat::<Chat>(CHAT);
    sandbox.chain.register(FORGE_CHAT, 903);
    sandbox
}

fn open(sandbox: &MemorySandbox, by: Origin, room: &str) {
    let open = RoomOp::Open(room.into());
    sandbox.chain.submit(by, CHAT, &open).unwrap();
}

fn archive(sandbox: &MemorySandbox, room: &str) -> Result<Vec<u8>, Error> {
    let archive = RoomOp::Archive(room.into());
    let forge_chat = Origin::Program(FORGE_CHAT.into());
    sandbox.chain.submit(forge_chat, CHAT, &archive)
}

fn owner(sandbox: &MemorySandbox, room: &str) -> Option<ownership::Party> {
    let query = ownership::Query::Record {
        program: CHAT.into(),
        key: ROOMS.key(&room.to_owned()),
    };
    let ownership::Reply::Record(record) = sandbox.chain.query(ownership::PROGRAM, &query).unwrap()
    else {
        panic!("Record answers a record");
    };
    record.map(|record| record.owner)
}

#[test]
fn hand_rooms_gives_forge_chat_every_room_forge_still_owns_page_by_page_and_no_one_elses() {
    let sandbox = sandbox();
    let rooms = ["forge:project:1", "forge:project:2", "forge:tools:7"];
    for room in rooms {
        open(&sandbox, Origin::Program("forge".into()), room);
    }
    open(&sandbox, Origin::Signed(STRANGER.to_vec()), "lobby");
    assert!(
        archive(&sandbox, rooms[0]).is_err(),
        "forge's room refuses forge-chat"
    );
    let hand = Op::HandRooms {
        after: None,
        limit: 2,
    };
    sandbox
        .frame(Origin::Signed(STRANGER.to_vec()), 1, TIME, &hand)
        .unwrap();
    sandbox.chain.at(5, TIME);
    let forge_chat = Some(ownership::Party::Program(FORGE_CHAT.into()));
    for room in rooms {
        assert_eq!(owner(&sandbox, room), forge_chat, "{room}");
        archive(&sandbox, room).unwrap();
    }
    assert_eq!(
        owner(&sandbox, "lobby"),
        Some(ownership::Party::Account(13))
    );
    assert!(
        archive(&sandbox, "lobby").is_err(),
        "a person's room stays theirs"
    );
    sandbox
        .frame(Origin::Signed(STRANGER.to_vec()), 6, TIME, &hand)
        .unwrap();
    sandbox.chain.at(10, TIME);
    for room in rooms {
        assert_eq!(
            owner(&sandbox, room),
            forge_chat,
            "a second walk changes nothing"
        );
    }
}
