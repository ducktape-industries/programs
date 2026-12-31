//! A working value of each huddle op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use resource_trait::{Address, Resource};

use crate::{Op, PageRequest, Place, Query, Which};

const CALL: &str = "call-7f3a";

fn call() -> String {
    CALL.into()
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn place() -> Place {
    Place {
        channel: "team".into(),
        thread: None,
    }
}

fn read_together() -> Address {
    Address::of(Resource::new("ducktape-industries/pages", "page", "12"))
}

pub(crate) fn start_at() -> Op {
    Op::StartAt {
        call: call(),
        at: read_together(),
        invited: vec![],
    }
}

pub(crate) fn on_at() -> Query {
    Query::OnAt {
        at: read_together(),
    }
}

pub(crate) fn held_on() -> Query {
    Query::HeldOn { call: call() }
}

pub(crate) fn start() -> Op {
    Op::Start {
        call: call(),
        invited: vec![18],
    }
}

pub(crate) fn invite() -> Op {
    Op::Invite {
        call: call(),
        accounts: vec![15],
    }
}

pub(crate) fn join() -> Op {
    Op::Join { call: call() }
}

pub(crate) fn join_through() -> Op {
    Op::JoinThrough {
        call: call(),
        node: [7; 32],
    }
}

pub(crate) fn leave() -> Op {
    Op::Leave { call: call() }
}

pub(crate) fn decline() -> Op {
    Op::Decline { call: call() }
}

pub(crate) fn end() -> Op {
    Op::End { call: call() }
}

pub(crate) fn knock() -> Op {
    Op::Knock { call: call() }
}

pub(crate) fn admit() -> Op {
    Op::Admit {
        call: call(),
        account: 15,
    }
}

pub(crate) fn turn_away() -> Op {
    Op::TurnAway {
        call: call(),
        account: 15,
    }
}

pub(crate) fn start_public() -> Op {
    Op::StartPublic {
        call: call(),
        title: Some("Office hours".into()),
    }
}

pub(crate) fn start_in() -> Op {
    Op::StartIn {
        call: call(),
        place: place(),
        invited: vec![],
    }
}

pub(crate) fn of_call() -> Query {
    Query::Call { id: call() }
}

pub(crate) fn mine() -> Query {
    Query::Mine { account: 18 }
}

pub(crate) fn ringing() -> Query {
    Query::Ringing { account: 18 }
}

pub(crate) fn knocks() -> Query {
    Query::Knocks { call: call() }
}

pub(crate) fn doors() -> Query {
    Query::Doors { account: 18 }
}

pub(crate) fn calls_of() -> Query {
    Query::CallsOf {
        account: 18,
        which: Which::Ringing,
        page: PageRequest::default(),
    }
}

pub(crate) fn doors_of() -> Query {
    Query::DoorsOf {
        account: 18,
        page: PageRequest::default(),
    }
}

pub(crate) fn at_door() -> Query {
    Query::AtDoor { call: call() }
}

pub(crate) fn knock_of() -> Query {
    Query::KnockOf {
        call: call(),
        account: 18,
    }
}

pub(crate) fn still_rung() -> Query {
    Query::StillRung { call: call() }
}

pub(crate) fn let_in() -> Query {
    Query::LetIn { account: 18 }
}

pub(crate) fn public_rooms() -> Query {
    Query::PublicRooms { page: page() }
}

pub(crate) fn public_room() -> Query {
    Query::PublicRoom { id: call() }
}

pub(crate) fn in_place() -> Query {
    Query::InPlace { place: place() }
}

pub(crate) fn in_channels() -> Query {
    Query::InChannels {
        channels: vec!["team".into(), "lobby".into()],
    }
}

pub(crate) fn held_at() -> Query {
    Query::HeldAt { call: call() }
}

pub(crate) fn link_progress() -> Query {
    Query::LinkProgress(::store::progress::LinkProgress {
        paths: vec![vec!["call".into(), call()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["call".into(), call()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}

pub(crate) fn run_out() -> Op {
    Op::RunOut {
        call: call(),
        account: 18,
        asking: crate::Asking::Ring,
        height: 4_200_000,
    }
}

pub(crate) fn take_out() -> Op {
    Op::TakeOut {
        call: call(),
        account: 18,
    }
}

pub(crate) fn leave_here() -> Op {
    Op::LeaveHere { call: call() }
}

pub(crate) fn join_from() -> Op {
    Op::JoinFrom {
        call: call(),
        node: [7; 32],
        window: "window-1".into(),
    }
}

pub(crate) fn leave_from() -> Op {
    Op::LeaveFrom {
        call: call(),
        window: "window-1".into(),
    }
}

pub(crate) fn announced() -> Op {
    Op::Announced(subscriber_trait::Announcement {
        n: 7,
        addresses: vec![
            "@ducktape-industries/conversations/@ducktape-industries/chat/room/team".into(),
        ],
        kind: messaging_trait::ACCESS_KIND.into(),
        by: None,
        height: 5_649_648,
        text: "who may post here may have changed".into(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    })
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::told::ASK.into(),
        id: format!("{}:18", call()),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::told::ASK.into(),
        id: format!("{}:18", call()),
    }
}

pub(crate) fn words() -> Query {
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::told::ASK, format!("{}:18", call()))
                    .expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Defined(crate::told::RING.into()),
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}
