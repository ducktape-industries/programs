//! A working value of each profile op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.

use crate::{BlobId, Carried, Delivery, Op, PageRequest, Query, Value, Wording};

pub(crate) fn set() -> Op {
    Op::Set {
        name: "logo".into(),
        value: Value::Blob {
            id: BlobId::Sha256([7; 32]),
            media: "image/png".into(),
        },
    }
}

pub(crate) fn clear() -> Op {
    Op::Clear {
        name: "logo".into(),
    }
}

pub(crate) fn exchange() -> Op {
    Op::Exchange { after: None }
}

pub(crate) fn answered() -> Op {
    Op::Answered {
        link: 1,
        revision: 1,
        delivery: Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn carried() -> Op {
    Op::Carried {
        link: 1,
        revision: 1,
        carried: Carried::example(),
    }
}

pub(crate) fn linked() -> Op {
    Op::Linked { link: Some(1) }
}

pub(crate) fn say() -> Op {
    let line = Wording {
        of: "task-view".into(),
        name: "all_finished".into(),
        english: "All finished".into(),
        line: "すべて完了".into(),
    };
    Op::Say {
        language: "ja".into(),
        lines: vec![line],
    }
}

pub(crate) fn spoken() -> Query {
    Query::Spoken {
        languages: vec!["ja-JP".into(), "en".into()],
        own: vec!["ko".into()],
        of: vec!["task-view".into(), "view".into()],
    }
}

pub(crate) fn said() -> Query {
    Query::Said {
        language: "ja".into(),
        of: "task-view".into(),
        page: PageRequest::first(100),
    }
}

pub(crate) fn worded() -> Query {
    Query::Worded {
        page: PageRequest::first(20),
    }
}

pub(crate) fn languages() -> Query {
    Query::Languages {
        of: "task-view".into(),
        name: "all_finished".into(),
    }
}

pub(crate) fn sentences() -> Query {
    Query::Sentences {
        program: "ducktape-industries/task".into(),
        of: Some("task-view".into()),
        language: "ja".into(),
        page: PageRequest::first(100),
    }
}

pub(crate) fn linked_logos() -> Query {
    Query::LinkedLogos { links: vec![1] }
}

pub(crate) fn entries() -> Query {
    Query::Entries {
        names: vec!["logo".into(), "bio".into()],
    }
}

pub(crate) fn names() -> Query {
    Query::Names {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn owners() -> Query {
    Query::Owners
}

pub(crate) fn kinds() -> Query {
    Query::Kinds
}
