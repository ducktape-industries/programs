//! A working value of each op and query of the role, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use store::PageRequest;

use crate::{Letting, Of, Op, Party, Query, Recorded, Rule, WhichGroup, WhichMembers, Whose};

fn files() -> String {
    "ducktape-industries/files".into()
}

fn key() -> Vec<u8> {
    b"guarded//home/ada/notes\0\0".to_vec()
}

fn me() -> Party {
    Party::Account(21)
}

pub(crate) fn transfer() -> Op {
    Op::Transfer {
        program: files(),
        key: key(),
        to: Party::Account(17),
    }
}

pub(crate) fn let_write() -> Op {
    Op::LetWrite {
        program: files(),
        key: key(),
        name: "notes.md".into(),
        to: Letting::Amended {
            add: vec![Party::Account(56)],
            remove: vec![Party::Account(17)],
        },
        like: None,
    }
}

pub(crate) fn record() -> Op {
    Op::Record {
        items: vec![Recorded {
            key: key(),
            whose: Whose::Of {
                owner: me(),
                kind: Some("files.path".into()),
                rule: Rule::OwnerOnly,
            },
        }],
    }
}

pub(crate) fn policies() -> Query {
    Query::Policies {
        owner: me(),
        page: PageRequest::default(),
    }
}

pub(crate) fn group_with() -> Query {
    Query::GroupWith {
        of: WhichGroup::Owners,
        members: WhichMembers::These(vec![18]),
    }
}

pub(crate) fn rule() -> Query {
    Query::Rule {
        of: Of::Item {
            program: files(),
            key: key(),
        },
        lets: vec![17],
    }
}
