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

pub(crate) fn account() -> Op {
    Op::Account {
        provider: "anthropic".into(),
        name: "team".into(),
        state: State::Ready,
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

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: 1,
        answer: Answer::Output(Vec::new()),
    }
}

pub(crate) fn events() -> Op {
    Op::Events(vec![Event {
        id: 1,
        seq: 0,
        data: b"data: {}\n".to_vec(),
    }])
}

pub(crate) fn end() -> Op {
    Op::End {
        id: 1,
        events: 1,
        end: End::Complete(Vec::new()),
    }
}

pub(crate) fn limited() -> Op {
    Op::Limited {
        id: 1,
        until: Some(1_200),
    }
}

pub(crate) fn expire() -> Op {
    Op::Expire { id: 1 }
}

pub(crate) fn refused() -> Op {
    Op::Refused {
        id: 1,
        why: "the model answered 401, authentication_error: invalid x-api-key".to_owned(),
    }
}

pub(crate) fn serving() -> Op {
    Op::Serving
}

pub(crate) fn migrate() -> Op {
    Op::Migrate { limit: 64 }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        delivery: Delivery::Events { deliver: vec![4] },
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![7; 32],
        limit: 64,
    }
}

pub(crate) fn opener() -> Op {
    Op::Opener {
        node: vec![7; 32],
        key: [5; 32],
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn ask_usage() -> Op {
    Op::AskUsage
}

pub(crate) fn usage() -> Op {
    Op::Usage(vec![Used {
        provider: "anthropic".into(),
        name: "team".into(),
        reading: Reading::Windows(vec![UsageWindow {
            name: "five_hour".into(),
            used: 70_000,
            reset: 1_796_300_000_000,
        }]),
        at: 1_796_290_000_000,
    }])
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

pub(crate) fn set_owners() -> Op {
    Op::SetOwners { group: 1 }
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

pub(crate) fn renews() -> Op {
    Op::Renews {
        account: example_registration(),
        at: 1_796_290_000_000,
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

pub(crate) fn lapsed() -> Op {
    Op::Lapsed {
        account: example_registration(),
        why: "the provider refused the refresh token: sign in again".into(),
    }
}

pub(crate) fn hand() -> Op {
    Op::Hand {
        owner: 18,
        work: crate::handed::Work {
            prompt: "Which of these tests depends on the time of day? Name each and say why."
                .into(),
            model: "gemini-4-hydrogen-high".into(),
            code: Some(crate::handed::Code {
                remote: "duck://example-0a1b2c3d/@ducktape-industries/forge/tools".into(),
                node: Some("https://node.example".into()),
                commit: "86981497b41d3c496175844adbf2e8952964e0a3".into(),
            }),
        },
        delivery: Delivery::Whole,
    }
}
