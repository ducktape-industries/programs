//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use harness_provider_trait::Lasts;

use crate::{Choice, Event, Limit, Op, PageRequest, Query, Question, Talk, Told};

const ADAPTER: &str = "harbor/acp-adapter-gardener";

fn node() -> Vec<u8> {
    vec![7; 32]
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

pub(crate) fn stays_open() -> Op {
    Op::StaysOpen {
        id: 9,
        last: Vec::new(),
        events: 2,
        answer: Vec::new(),
        kept: b"{}".to_vec(),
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

pub(crate) fn adapt() -> Op {
    Op::Adapt {
        adapter: ADAPTER.into(),
        choice: Choice::On {
            code: abi::BlobId::Sha256([0xab; 32]),
        },
    }
}

pub(crate) fn allow_questions() -> Op {
    Op::AllowQuestions {
        agent: 42,
        node: node(),
        command: "fern".into(),
        allowed: true,
    }
}

pub(crate) fn take() -> Op {
    Op::Take { id: 9 }
}

pub(crate) fn carry_on() -> Op {
    Op::CarryOn
}

pub(crate) fn left() -> Op {
    let five_hours = Limit {
        name: Some("Five Hour Limit".into()),
        part: Some("Fern models".into()),
        lasts: Some(Lasts::Minutes(300)),
        used: 340_000,
        resets: Some(1_798_639_800_000),
    };
    Op::Left {
        command: "fern".into(),
        session: Some("5f0c7a52".into()),
        left: Told::Read(vec![five_hours.into()]),
    }
}

pub(crate) fn adapters() -> Query {
    Query::Adapters {
        page: PageRequest::first(20),
    }
}

pub(crate) fn set_up() -> Query {
    Query::SetUp {
        adapter: ADAPTER.into(),
        folder: "/home/ada/agents/garden".into(),
    }
}

pub(crate) fn takes() -> Query {
    Query::Takes {
        node: node(),
        ids: vec![9, 11],
    }
}

pub(crate) fn enough() -> Query {
    Query::Enough { id: 9 }
}

pub(crate) fn interrupts() -> Query {
    Query::Interrupts {
        id: 9,
        has_worked: true,
    }
}

pub(crate) fn plans() -> Query {
    Query::Plans {
        agent: 42,
        provider: ADAPTER.into(),
    }
}

pub(crate) fn returned() -> Query {
    Query::Returned {
        id: 9,
        calls: vec!["9-0000000000000001ab".into()],
    }
}

pub(crate) fn hide_steps() -> Op {
    Op::HideSteps {
        agent: 42,
        hidden: true,
    }
}

pub(crate) fn hides_steps() -> Query {
    Query::HidesSteps { agent: 42 }
}

pub(crate) fn open() -> Query {
    Query::Open {
        node: node(),
        page: PageRequest::first(20),
    }
}
