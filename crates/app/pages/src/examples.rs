//! A working value of each pages op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlockEdit, Kind, Op, PageRequest, Place, Query, Splice};

pub(crate) fn create_page() -> Op {
    Op::CreatePage {
        page: 7,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    }
}

pub(crate) fn edit() -> Op {
    Op::Edit {
        page: 7,
        tag: 1,
        edits: vec![
            BlockEdit::Insert {
                block: 11,
                parent: None,
                after: None,
                kind: Kind::Paragraph,
                text: "Hello".into(),
                marks: Vec::new(),
            },
            BlockEdit::EditText {
                block: 11,
                rev: 0,
                edits: vec![Splice {
                    at: 5,
                    delete: 0,
                    insert: ", world".into(),
                }],
            },
        ],
    }
}

pub(crate) fn page() -> Query {
    Query::Page { page: 7 }
}

pub(crate) fn blocks() -> Query {
    Query::Blocks {
        page: 7,
        list: PageRequest::first(50),
    }
}

pub(crate) fn since() -> Query {
    Query::Since {
        page: 7,
        after: 0,
        limit: None,
    }
}

pub(crate) fn placed() -> Query {
    Query::Placed {
        place: Place::Shared,
        list: PageRequest::first(20),
    }
}
