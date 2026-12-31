//! An example of each op, as an agent edits and sends it.
use abi::role::halo::http::Method;

use crate::*;

const NODE: [u8; 32] = [7; 32];

pub(crate) fn add() -> Op {
    Op::Add {
        node: NODE.to_vec(),
        name: "team".into(),
        base: "https://api.anthropic.com".into(),
        kind: Kind::Key,
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn add_many() -> Op {
    Op::AddMany {
        node: NODE.to_vec(),
        accounts: vec![Addition {
            name: "team".into(),
            base: "https://api.anthropic.com".into(),
            kind: Kind::Key,
            sealed: b"age-encryption.org/v1 ...".to_vec(),
            allow_failure: true,
        }],
    }
}

pub(crate) fn remove() -> Op {
    Op::Remove {
        provider: "anthropic".into(),
        name: "team".into(),
    }
}

pub(crate) fn request() -> Op {
    Op::Request {
        provider: "anthropic".into(),
        prefer: Some("team".into()),
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: vec![("content-type".into(), "application/json".into())],
        },
        body: vec![abi::BlobId::Sha256([1; 32])],
        delivery: Delivery::Events { deliver: vec![4] },
        wait: None,
    }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        delivery: Delivery::Events { deliver: vec![4] },
    }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![7; 32],
        limit: 64,
    }
}

pub(crate) fn ask_usage() -> Op {
    Op::AskUsage
}

pub(crate) fn order() -> Op {
    Op::Order {
        provider: "anthropic".into(),
        name: "team".into(),
        at: 0,
    }
}

pub(crate) fn ahead() -> Op {
    Op::Ahead {
        provider: "anthropic".into(),
        name: "team".into(),
        of: "personal".into(),
    }
}

pub(crate) fn rejoin() -> Op {
    Op::Rejoin {
        delivery: Delivery::Batches { deliver: vec![4] },
    }
}

pub(crate) fn register() -> Op {
    Op::Register {
        node: NODE.to_vec(),
        name: "team".into(),
        base: "https://api.anthropic.com".into(),
        kind: Kind::Key,
        sealed: b"age-encryption.org/v1 ...".to_vec(),
        label: "Work".into(),
    }
}

pub(crate) fn join() -> Op {
    Op::Join {
        provider: "llamacpp".into(),
        node: NODE.to_vec(),
        name: "desk".into(),
        base: "http://127.0.0.1:8080".into(),
        kind: Kind::None,
        sealed: Vec::new(),
        label: Some("Desk".into()),
    }
}

pub(crate) fn adapt() -> Op {
    Op::Adapt {
        provider: "google".into(),
        chosen: Some(crate::Chosen {
            program: "ducktape-industries/model-adapter-google".into(),
            code: abi::BlobId::Sha256([1; 32]),
        }),
    }
}

pub(crate) fn label() -> Op {
    Op::Label {
        account: Registered {
            provider: "anthropic".into(),
            name: "team".into(),
            number: Some(1),
        },
        label: "Office".into(),
    }
}

pub(crate) fn checked() -> Op {
    Op::Checked(vec![(
        Registered {
            provider: "anthropic".into(),
            name: "team".into(),
            number: Some(1),
        },
        State::Ready,
    )])
}

fn example_registration() -> Registered {
    Registered {
        provider: "anthropic".into(),
        name: "team".into(),
        number: Some(1),
    }
}

pub(crate) fn report() -> Op {
    let attempt = Attempt {
        call: 1,
        turn: 1,
        account: example_registration(),
    };
    let report = Report::Answer(
        Answer::Failed("could not open the request".into()),
        Evidence::default(),
    );
    Op::Report { attempt, report }
}

pub(crate) fn own_told() -> Op {
    let attempt = Attempt {
        call: 1,
        turn: 1,
        account: example_registration(),
    };
    Op::OwnTold {
        attempt,
        key: vec![0xab; 32],
        upto: None,
    }
}

pub(crate) fn own_forgotten() -> Op {
    Op::OwnForgotten {
        agent: 21,
        talk: "7".into(),
        since: 6_349_000,
        files: 1,
    }
}

pub(crate) fn measured() -> Op {
    Op::Measured(vec![Measurement {
        account: example_registration(),
        since: 0,
        at: 1_796_290_000_000,
        reading: Reading::Unread("No usage windows were returned.".into()),
    }])
}

pub(crate) fn unroutable() -> Op {
    Op::Unroutable {
        provider: "anthropic".into(),
    }
}

pub(crate) fn open_lanes() -> Op {
    Op::OpenLanes
}

pub(crate) fn request_for() -> Op {
    Op::RequestFor {
        provider: "google".into(),
        capability: Capability::Image,
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: vec![("content-type".into(), "application/json".into())],
        },
        body: vec![abi::BlobId::Sha256([1; 32])],
        delivery: Delivery::Whole,
    }
}

pub(crate) fn renew() -> Op {
    Op::Renew {
        account: example_registration(),
        at: 1_796_290_000_000,
    }
}

pub(crate) fn holds() -> Op {
    Op::Holds {
        account: example_registration(),
        ends: 1_796_290_060_000,
        renews_at: 1_796_290_000_000,
    }
}

pub(crate) fn renewed() -> Op {
    Op::Renewed {
        account: example_registration(),
        number: 1,
        ends: 1_796_290_060_000,
        renews_at: 1_796_290_000_000,
    }
}

pub(crate) fn unrenewed() -> Op {
    Op::Unrenewed {
        account: example_registration(),
        number: None,
        ends: 1_796_290_060_000,
        renews_at: 1_796_290_000_000,
    }
}

pub(crate) fn lapsed() -> Op {
    Op::Lapsed {
        account: example_registration(),
        why: "the provider refused the refresh token: sign in again".into(),
    }
}
