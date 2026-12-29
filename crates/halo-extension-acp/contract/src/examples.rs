//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use crate::{Event, Op, PageRequest, Query, Question, Talk};

const COMMAND: &str = "coder";

fn node() -> Vec<u8> {
    vec![7; 32]
}

pub(crate) fn tie() -> Op {
    Op::Tie {
        agent: 42,
        node: node(),
        command: COMMAND.into(),
        questions_allowed: false,
    }
}

pub(crate) fn untie() -> Op {
    Op::Untie { agent: 42 }
}

pub(crate) fn answer() -> Op {
    Op::Answer { id: 9, yes: true }
}

pub(crate) fn began() -> Op {
    Op::Began {
        id: 9,
        talk: Talk {
            name: "room/kitchen/12".into(),
            session: "5f0c7a52".into(),
        },
    }
}

pub(crate) fn events() -> Op {
    Op::Events(vec![Event {
        id: 9,
        seq: 1,
        data: b"data: {\"end\":{\"index\":0}}\n".to_vec(),
    }])
}

pub(crate) fn asks() -> Op {
    Op::Asks {
        id: 9,
        question: Question {
            title: "Run cargo test".into(),
            shows: "cargo test --workspace".into(),
        },
        kept: b"{}".to_vec(),
    }
}

pub(crate) fn goes_on() -> Op {
    Op::GoesOn { id: 9 }
}

pub(crate) fn under_way() -> Op {
    Op::UnderWay {
        id: 9,
        call: "9-0000000000000001ab".into(),
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        id: 9,
        last: Vec::new(),
        events: 2,
        answer: Vec::new(),
        forgets: None,
    }
}

pub(crate) fn changed() -> Op {
    Op::Changed {
        id: 9,
        sha256: [0xab; 32],
    }
}

pub(crate) fn stopped() -> Op {
    Op::Stopped { id: 9 }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: node(),
        limit: 100,
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn tied() -> Query {
    Query::Tied { agent: 42 }
}

pub(crate) fn ties() -> Query {
    Query::Ties {
        page: PageRequest::first(20),
    }
}

pub(crate) fn returned() -> Query {
    Query::Returned {
        id: 9,
        calls: vec!["9-0000000000000001ab".into()],
    }
}
