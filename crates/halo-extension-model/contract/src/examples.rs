//! An example of each op, as an agent edits and sends it.
use abi::role::halo::http::Method;

use crate::*;

const NODE: [u8; 32] = [7; 32];

pub(crate) fn add() -> Op {
    Op::Add {
        node: NODE.to_vec(),
        provider: "anthropic".into(),
        name: "team".into(),
        base: "https://api.anthropic.com".into(),
        kind: Kind::Key,
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn remove() -> Op {
    Op::Remove {
        provider: "anthropic".into(),
        name: "team".into(),
    }
}

pub(crate) fn members() -> Op {
    Op::Members {
        node: NODE.to_vec(),
        add: true,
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
        wait: Some(DEFAULT_WAIT),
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
