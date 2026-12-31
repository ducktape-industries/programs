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

pub(crate) fn live_feed() -> Query {
    Query::LiveFeed {
        requester: "ducktape-industries/harness".into(),
        delivery: crate::Delivery::Events {
            deliver: vec![4, 7, 0, 0, 0, 0, 0, 0, 0],
        },
    }
}

pub(crate) fn may_hear() -> Query {
    Query::MayHear {
        call: 7,
        turn: 1,
        node: NODE.to_vec(),
        key: vec![0xcd; 32],
    }
}

pub(crate) fn own_rounds() -> Query {
    Query::OwnRounds {
        person: 18,
        page: page(),
    }
}

pub(crate) fn may_tell() -> Query {
    Query::MayTell {
        call: 7,
        turn: 1,
        node: NODE.to_vec(),
        key: vec![0xcd; 32],
    }
}

pub(crate) fn own_due() -> Query {
    Query::OwnDue {
        node: NODE.to_vec(),
        agent: 21,
        talk: "7".into(),
        since: 6_349_000,
    }
}

pub(crate) fn usage() -> Query {
    Query::Usage { page: page() }
}

pub(crate) fn answerers() -> Query {
    Query::Answerers { page: page() }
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

pub(crate) fn ways_to_add() -> Query {
    Query::WaysToAdd {
        languages: vec!["ko-KR".into(), "en-US".into()],
        page: page(),
    }
}

pub(crate) fn how_many_wait() -> Query {
    Query::HowManyWait
}

pub(crate) fn in_short() -> Query {
    Query::InShort { page: page() }
}

pub(crate) fn sign_in() -> Query {
    Query::SignIn {
        provider: "openai".into(),
        way: "chatgpt".into(),
        challenge: "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".into(),
        state: "af0ifjsldkj".into(),
        nonce: "n-0S6_WzA2Mj".into(),
    }
}

pub(crate) fn adapters() -> Query {
    Query::Adapters { page: page() }
}

pub(crate) fn adapter_of() -> Query {
    Query::AdapterOf {
        provider: "anthropic".into(),
    }
}

pub(crate) fn under_way() -> Query {
    Query::UnderWay { page: page() }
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

pub(crate) fn panels() -> Query {
    Query::Panels(notifier_trait::PanelsFor {
        account: 18,
        rows: 8,
    })
}

pub(crate) fn standstill() -> Query {
    Query::Standstill {
        provider: "anthropic".into(),
    }
}

pub(crate) fn words() -> Query {
    use notifier_trait::{Actor, Change, Kind, Object, Reason, Reported, Source};
    let object = Object::new(
        crate::OUT_OF_USE,
        "09000000616e7468726f706963040000006d61696e",
    );
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 41,
            source: Source {
                program: crate::PROGRAM.into(),
                object: object.expect("named"),
            },
            revision: 1,
            recipient: 1012,
            reason: Reason::Defined(crate::OUT_OF_USE.into()),
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Program(crate::PROGRAM.into()),
            cause: ::program::Cause::Direct,
            height: 1200,
        })),
    }
}
