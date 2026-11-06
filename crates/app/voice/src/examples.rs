//! A working value of each voice op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{Op, Query};

const SESSION: &str = "talk-1";
const RING: &str = "callback-1";
const ROOM: &str = "dm-17-18";
const PERSON: u64 = 18;
const AGENT: u64 = 17;

pub(crate) fn open() -> Op {
    Op::Open {
        session: SESSION.into(),
        room: ROOM.into(),
        with: AGENT,
        offer: "v=0\r\n".into(),
        answers: None,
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

pub(crate) fn openers() -> Query {
    Query::Openers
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

pub(crate) fn ringing() -> Query {
    Query::Ringing {
        account: PERSON,
        page: crate::PageRequest::first(8),
    }
}

pub(crate) fn setup() -> Query {
    Query::Setup
}
