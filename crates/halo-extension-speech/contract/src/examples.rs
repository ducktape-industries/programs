//! A working value of each speech op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use ::program::Principal;

use crate::{Asked, Endpoint, Op, Query, SEALED};

const SESSION: &str = "talk-1";
const RING: &str = "callback-1";
const ROOM: &str = "dm-7-8";
const PERSON: u64 = 8;
const AGENT: u64 = 7;
const NODE: [u8; 32] = [7; 32];

fn sealed() -> Vec<u8> {
    [SEALED, b"..."].concat()
}

fn endpoint() -> Endpoint {
    Endpoint {
        url: "https://api.openai.com/v1/live/sessions".into(),
        sealed: sealed(),
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        session: SESSION.into(),
        room: ROOM.into(),
        with: AGENT,
        node: NODE.to_vec(),
        offer: sealed(),
        to: vec![9; crate::RECIPIENT],
        answers: None,
    }
}

pub(crate) fn serve() -> Op {
    Op::Serve {
        node: NODE.to_vec(),
        endpoint: Some(endpoint()),
    }
}

pub(crate) fn relay() -> Op {
    Op::Relay {
        node: NODE.to_vec(),
        asked: Asked {
            id: SESSION.into(),
            setup: r#"{"model":"gpt-live-1"}"#.into(),
            offer: sealed(),
            to: vec![9; crate::RECIPIENT],
            endpoint: endpoint(),
        },
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: 1,
        answer: halo_queue::Answer::Failed("the service could not be reached".into()),
    }
}

pub(crate) fn lapse() -> Op {
    Op::Lapse { id: 1 }
}

pub(crate) fn serving() -> Query {
    Query::Serving {
        page: crate::PageRequest::first(8),
    }
}

pub(crate) fn pending() -> Query {
    Query::Pending {
        node: NODE.to_vec(),
        page: crate::PageRequest::first(8),
    }
}

pub(crate) fn close() -> Op {
    Op::Close {
        session: SESSION.into(),
    }
}

pub(crate) fn ring() -> Op {
    Op::Ring {
        ring: RING.into(),
        to: PERSON,
        room: ROOM.into(),
        reason: "The release you asked about is out".into(),
    }
}

pub(crate) fn decline() -> Op {
    Op::Decline { ring: RING.into() }
}

pub(crate) fn set_setup() -> Op {
    Op::SetSetup {
        setup:
            r#"{"model":"gpt-live-1","instructions":"Be brief.","delegation":{"type":"client"}}"#
                .into(),
    }
}

pub(crate) fn write_setup() -> Op {
    Op::WriteSetup {
        setup:
            r#"{"model":"gpt-live-1","instructions":"Be brief.","delegation":{"type":"client"}}"#
                .into(),
        over: r#"{"model":"gpt-live-1","delegation":{"type":"client"}}"#.into(),
    }
}

pub(crate) fn reword_setup() -> Op {
    Op::RewordSetup {
        find: "Speak English.".into(),
        with: "Speak Korean. Greet the person with one short sentence as the call begins.".into(),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { ring: RING.into() }
}

pub(crate) fn bill() -> Op {
    Op::Bill {
        session: SESSION.into(),
        seconds: 134,
    }
}

pub(crate) fn set_budget() -> Op {
    Op::SetBudget { cents: Some(1000) }
}

pub(crate) fn set_openers() -> Op {
    Op::SetOpeners {
        accounts: vec![PERSON],
    }
}

pub(crate) fn set_opener() -> Op {
    Op::SetOpener {
        account: PERSON,
        may: true,
    }
}

pub(crate) fn openers() -> Query {
    Query::Openers
}

pub(crate) fn spent() -> Query {
    Query::Spent
}

pub(crate) fn manages() -> Query {
    Query::Manages { account: 18 }
}

pub(crate) fn spending() -> Query {
    Query::Spending
}

pub(crate) fn session() -> Query {
    Query::Session { id: SESSION.into() }
}

pub(crate) fn ring_of() -> Query {
    Query::Ring { id: RING.into() }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(store::labels::LinkPreviews {
        paths: vec![vec![ROOM.into(), RING.into()]],
        page: crate::PageRequest::first(8),
    })
}

pub(crate) fn ringing() -> Query {
    Query::Ringing {
        account: PERSON,
        page: crate::PageRequest::first(8),
    }
}

pub(crate) fn setup() -> Query {
    Query::Setup
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![0; 32],
        limit: 32,
    }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::told::SESSION.into(),
        id: SESSION.into(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: crate::told::SESSION.into(),
        id: SESSION.into(),
        sender: Principal::Account(PERSON),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: crate::told::SESSION.into(),
        id: SESSION.into(),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::told::RING.into(),
        id: "callback-1".into(),
    }
}

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::told::RING, "callback-1")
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
