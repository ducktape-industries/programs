//! A working value of each quickchat op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Principal, Query};

pub(crate) fn open() -> Op {
    Op::Open { agent: 7 }
}

pub(crate) fn retitle() -> Op {
    Op::Retitle {
        quickchat: 12,
        title: "What the spring menus cost".into(),
    }
}

pub(crate) fn ask() -> Op {
    Op::Ask {
        agent: 7,
        message_id: "ask-menus-1".into(),
        blocks: vec![messaging_trait::Block::Paragraph(vec![
            messaging_trait::Span {
                marks: vec![],
                text: "What did the menus for the spring opening cost us?".into(),
            },
        ])],
    }
}

pub(crate) fn ask_aside() -> Op {
    Op::AskAside {
        agent: 7,
        message_id: "tidy-menus-1".into(),
        blocks: vec![messaging_trait::Block::Paragraph(vec![
            messaging_trait::Span {
                marks: vec![],
                text: "Put these rooms and pages in folders.".into(),
            },
        ])],
    }
}

pub(crate) fn say() -> Op {
    Op::Say {
        agent: 7,
        message_id: "say-menus-2".into(),
        blocks: vec![messaging_trait::Block::Paragraph(vec![
            messaging_trait::Span {
                marks: vec![],
                text: "And what did we pay the printer the year before?".into(),
            },
        ])],
    }
}

pub(crate) fn go_on() -> Op {
    Op::GoOn { agent: 7 }
}

pub(crate) fn renew() -> Op {
    Op::Renew { quickchat: 12 }
}

pub(crate) fn open_for() -> Op {
    Op::OpenFor {
        agent: 7,
        message_id: "ask-menus-1".into(),
        is_aside: false,
    }
}

pub(crate) fn make_key() -> Op {
    Op::MakeKey { quickchat: 12 }
}

pub(crate) fn name() -> Op {
    Op::Name {
        quickchat: 12,
        words: "[[sealed:7/name/1f3a:c0ffee:AQAAAA]]".into(),
    }
}

pub(crate) fn names() -> Query {
    Query::Names {
        quickchats: vec![12, 13],
        page: PageRequest::first(20),
    }
}

pub(crate) fn going() -> Query {
    Query::Going {
        account: 3,
        agent: 7,
    }
}

pub(crate) fn quickchat() -> Query {
    Query::Quickchat { quickchat: 12 }
}

pub(crate) fn mine() -> Query {
    Query::Mine {
        account: 3,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn titles() -> Query {
    Query::Titles {
        quickchats: vec![12, 13],
    }
}

pub(crate) fn listed() -> Query {
    Query::Listed {
        account: 3,
        quickchats: vec![12, 13],
    }
}

pub fn discussable() -> Query {
    Query::Discussable {
        kind: "quickchat".into(),
        id: "12".into(),
    }
}

pub fn may_post() -> Query {
    Query::MayPost {
        kind: "quickchat".into(),
        id: "12".into(),
        sender: Principal::Account(3),
    }
}

pub fn label() -> Query {
    Query::Label {
        kind: "quickchat".into(),
        id: "12".into(),
    }
}

pub fn hearing() -> Query {
    Query::Hearing {
        kind: "quickchat".into(),
        id: "12".into(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["12".into()], vec!["13".into()]],
        page: PageRequest {
            after: None,
            limit: Some(2),
        },
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(::store::things::LinkThings {
        paths: vec![vec!["7".into(), "12".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn links_listed() -> Query {
    Query::LinksListed(::store::things::LinksListed {
        page: PageRequest::first(20),
    })
}
