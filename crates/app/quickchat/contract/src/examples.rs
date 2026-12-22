//! A working value of each quickchat op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Principal, Query};

pub(crate) fn open() -> Op {
    Op::Open { agent: 21 }
}

pub(crate) fn retitle() -> Op {
    Op::Retitle {
        quickchat: 7,
        title: "Why the release build is slow".into(),
    }
}

pub(crate) fn ask() -> Op {
    Op::Ask {
        agent: 21,
        message_id: "ask-15-1".into(),
        blocks: vec![conversations_contract::Block::Paragraph(vec![
            conversations_contract::Span {
                marks: vec![],
                text: "Why is the release build slow?".into(),
            },
        ])],
    }
}

pub(crate) fn register() -> Op {
    Op::Register
}

pub(crate) fn quickchat() -> Query {
    Query::Quickchat { quickchat: 7 }
}

pub(crate) fn mine() -> Query {
    Query::Mine {
        account: 15,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn titles() -> Query {
    Query::Titles {
        quickchats: vec![7, 8],
    }
}

pub fn discussable() -> Query {
    Query::Discussable {
        kind: "quickchat".into(),
        id: "7".into(),
    }
}

pub fn may_post() -> Query {
    Query::MayPost {
        kind: "quickchat".into(),
        id: "7".into(),
        sender: Principal::Account(15),
    }
}

pub fn label() -> Query {
    Query::Label {
        kind: "quickchat".into(),
        id: "7".into(),
    }
}

pub fn hearing() -> Query {
    Query::Hearing {
        kind: "quickchat".into(),
        id: "7".into(),
    }
}
