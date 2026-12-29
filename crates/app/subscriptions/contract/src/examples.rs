//! A working value of each subscriptions op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{Announced, Op, PageRequest, Query};

const CHANGE: &str = "@ducktape-industries/forge/billing/change/7";

pub(crate) fn subscribe() -> Op {
    Op::Subscribe {
        address: CHANGE.into(),
        deliver: vec![9],
    }
}

pub(crate) fn subscribe_to_public() -> Op {
    Op::SubscribeToPublic {
        address: CHANGE.into(),
        deliver: vec![0],
    }
}

pub(crate) fn unsubscribe() -> Op {
    Op::Unsubscribe {
        address: CHANGE.into(),
    }
}

pub(crate) fn announce() -> Op {
    Op::Announce(Announced {
        addresses: vec![CHANGE.into()],
        kind: "merged".into(),
        by: Some(7),
        text: "change 7 merged into main".into(),
        settles: true,
        asks: true,
        closed: true,
        related: Vec::new(),
        event: Vec::new(),
    })
}

pub(crate) fn announce_to() -> Op {
    Op::AnnounceTo {
        announced: Announced {
            addresses: vec![
                "@ducktape-industries/conversations/%40ducktape-industries/chat/room/dm-3-7".into(),
            ],
            kind: "posted".into(),
            by: Some(3),
            text: "message 12 posted".into(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: Vec::new(),
        },
        readers: vec![3, 7],
    }
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn subscribers() -> Query {
    Query::Subscribers {
        address: CHANGE.into(),
        page: page(),
    }
}

pub(crate) fn newest() -> Query {
    Query::Newest { page: page() }
}

pub(crate) fn asks() -> Query {
    Query::Asks { page: page() }
}

pub(crate) fn undelivered() -> Query {
    Query::Undelivered {
        subscriber: "ducktape-industries/task".into(),
        page: page(),
    }
}
