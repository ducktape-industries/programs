//! The fence around users of another network: they write here only in the Relay a resource's
//! program sends as them, never with an op of their own.
use identity_contract::FOREIGN;

use super::*;

const AFAR: Principal = Principal::Account(FOREIGN | 5);

#[test]
fn a_user_of_another_network_writes_only_through_the_resources_program() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "hello", None);
    let direct = [
        post(GENERAL, "c1", "straight in", None),
        react(1, "👍", true),
        Op::Listen {
            resource: room(GENERAL),
            listening: true,
        },
    ];
    for op in direct {
        assert_eq!(
            talk.refused(&AFAR, op.clone()),
            code::UNAUTHORIZED,
            "{op:?}"
        );
    }
    let relay = Op::Relay {
        resource: room(GENERAL),
        author: AFAR,
        write: crate::Carried::Post {
            thread: None,
            message_id: "rooms:1:c1".into(),
            blocks: parse_message("over the link"),
        },
    };
    assert_eq!(talk.refused(&BO, relay.clone()), code::UNAUTHORIZED);
    talk.ok(&ROOM_PROGRAM, relay);
    assert_eq!(talk.message(2).author, AFAR);
}

#[test]
fn a_user_of_another_network_leaves_no_notice_where_it_may_not_post() {
    let mut talk = Talk::with_room(Posting::Asked);
    let relay = |write| Op::Relay {
        resource: room(GENERAL),
        author: AFAR,
        write,
    };
    let posted = relay(crate::Carried::Post {
        thread: None,
        message_id: "rooms:1:c1".into(),
        blocks: parse_message("over the link"),
    });
    let noticed = relay(crate::Carried::Notify {
        thread: None,
        message_id: "rooms:1:n1".into(),
        notice: crate::Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: crate::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns: Vec::new(),
        },
        text: None,
    });
    for write in [&posted, &noticed] {
        let refused = talk.refused(&ROOM_PROGRAM, write.clone());
        assert_eq!(refused, code::UNAUTHORIZED, "{write:?}");
    }
    talk.rooms_do(RoomsOp::Seat {
        id: GENERAL.into(),
        who: AFAR,
        member: true,
    });
    talk.ok(&ROOM_PROGRAM, noticed);
    assert_eq!(talk.message(1).author, AFAR);
}
