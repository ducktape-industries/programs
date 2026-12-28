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

pub(crate) fn open_lanes() -> Op {
    Op::OpenLanes
}

pub(crate) fn unroutable() -> Op {
    Op::Unroutable {
        provider: "anthropic".into(),
    }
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

pub(crate) fn open_sign_in() -> Op {
    Op::OpenSignIn {
        provider: "anthropic".into(),
        account: sign_in::Joining::Again {
            name: "claude-15-1".into(),
        },
        node: None,
        helper: Some(21),
    }
}

pub(crate) fn finish_sign_in() -> Op {
    Op::FinishSignIn {
        number: 7,
        returned: "ac_7Qx0#E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM".into(),
    }
}

pub(crate) fn report_sign_in() -> Op {
    Op::ReportSignIn {
        number: 7,
        report: sign_in::SignInReport::Refused(
            "Anthropic did not take that code: it ran out".into(),
        ),
    }
}

pub(crate) fn add_key() -> Op {
    Op::AddKey {
        provider: "anthropic".into(),
        account: sign_in::Joining::New {
            way: "anthropic-key".into(),
            label: "Work".into(),
        },
        node: NODE.to_vec(),
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn ask_login() -> Op {
    Op::AskLogin {
        account: example_registration(),
        to: [5; 32],
    }
}

pub(crate) fn report_login() -> Op {
    Op::ReportLogin {
        account: example_registration(),
        to: [5; 32],
        named: login::Named::Sealed(b"age-encryption.org/v1 ...".to_vec()),
    }
}
