//! A working value of each op and query of the role, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Kept, Letting, Need, Op, Party, Query, Reader, Resource};

const PATH: &str = "/home/ada/notes";

fn files() -> String {
    "ducktape-industries/files".into()
}

pub(crate) fn set_list() -> Op {
    Op::SetList {
        program: files(),
        key: PATH.into(),
        to: Letting::Amended {
            add: vec![Party::Account(56)],
            remove: vec![Party::Account(17)],
        },
    }
}

pub(crate) fn moved() -> Op {
    Op::Move {
        program: files(),
        from: PATH.into(),
        to: "/home/ada/archive".into(),
    }
}

pub(crate) fn writers() -> Query {
    Query::Writers {
        program: files(),
        key: format!("{PATH}/a.md"),
    }
}

pub(crate) fn readable() -> Query {
    Query::Readable {
        reader: Reader::Account(21),
    }
}

pub(crate) fn judge_own() -> Query {
    let whose = |key: &str, owner| Kept {
        key: key.into(),
        resource: Resource {
            owner,
            default: None,
        },
    };
    Query::JudgeOwn {
        actor: vec![Party::Account(17)],
        needs: vec![Need::write("threads/4871")],
        kept: vec![
            whose("threads/4871", Some(Party::Account(21))),
            whose("threads", None),
        ],
    }
}
