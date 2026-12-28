//! A working value of each model query, as `#[tool_query]` names them: what an agent edits rather
//! than build one from the schema.
use crate::{PageRequest, Query};

const NODE: [u8; 32] = [0xab; 32];

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn accounts() -> Query {
    Query::Accounts { page: page() }
}

pub(crate) fn node() -> Query {
    Query::Node {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn sealed() -> Query {
    Query::Sealed {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn ready() -> Query {
    Query::Ready {
        provider: "anthropic".into(),
    }
}

pub(crate) fn availability() -> Query {
    Query::Availability {
        usage: crate::UsageCheck::Known,
        provider: "anthropic".into(),
    }
}

pub(crate) fn delivering_calls() -> Query {
    Query::DeliveringCalls {
        requester: "ducktape-industries/harness".into(),
        delivery: crate::Delivery::Events {
            deliver: vec![4, 7, 0, 0, 0, 0, 0, 0, 0],
        },
        page: page(),
    }
}

pub(crate) fn usage() -> Query {
    Query::Usage { page: page() }
}

pub(crate) fn answerers() -> Query {
    Query::Answerers { page: page() }
}

pub(crate) fn opener() -> Query {
    Query::Opener
}

pub(crate) fn calls() -> Query {
    Query::Calls {
        node: NODE.to_vec(),
        page: page(),
    }
}

pub(crate) fn order() -> Query {
    Query::Order {
        provider: "anthropic".into(),
    }
}

pub(crate) fn owners() -> Query {
    Query::Owners
}

pub(crate) fn status() -> Query {
    Query::Status { page: page() }
}

pub(crate) fn queued() -> Query {
    Query::Queued { page: page() }
}

pub(crate) fn limits() -> Query {
    Query::Limits { page: page() }
}

pub(crate) fn unreached() -> Query {
    Query::Unreached { page: page() }
}

pub(crate) fn ways() -> Query {
    Query::Ways { page: page() }
}

pub(crate) fn ways_in() -> Query {
    Query::WaysIn {
        languages: vec!["ko-KR".into(), "en-US".into()],
        page: page(),
    }
}

pub(crate) fn availability_for() -> Query {
    Query::AvailabilityFor {
        provider: "google".into(),
        capability: crate::Capability::Image,
        usage: crate::UsageCheck::Known,
    }
}

pub(crate) fn link_glances() -> Query {
    Query::LinkGlances(::store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: page(),
    })
}

pub(crate) fn ways_handed() -> Query {
    Query::WaysHanded {
        languages: vec!["ko-KR".into(), "en-US".into()],
        page: page(),
    }
}

pub(crate) fn sign_ins() -> Query {
    Query::SignIns { opener: 15 }
}

pub(crate) fn login() -> Query {
    Query::Login {
        provider: "anthropic".into(),
        name: "claude-15-1".into(),
    }
}

pub(crate) fn panels() -> Query {
    Query::Panels(notifications_contract::PanelsFor {
        account: 18,
        rows: 8,
    })
}
