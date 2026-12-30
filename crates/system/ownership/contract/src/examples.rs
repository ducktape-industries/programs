//! A working value of each ownership op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.

use crate::{Adopted, Op, PageRequest, Party, Query, Reach, Rule, Scope, Writers};

const GROUP: u64 = 1;

const POLICY: u64 = 3;

fn files() -> String {
    "ducktape-industries/files".into()
}

fn key() -> Vec<u8> {
    b"guarded//home/ada/notes\0\0".to_vec()
}

fn me() -> Party {
    Party::Account(21)
}

pub(crate) fn create() -> Op {
    Op::Create {
        name: "Team".into(),
        write: Writers::Listed(vec![Party::Account(17)]),
    }
}

pub(crate) fn edit() -> Op {
    Op::Edit {
        policy: POLICY,
        name: "Team".into(),
        write: Writers::Listed(vec![Party::Account(17), Party::Account(56)]),
    }
}

pub(crate) fn amend() -> Op {
    Op::Amend {
        policy: POLICY,
        name: None,
        add: vec![Party::Account(56)],
        remove: vec![Party::Account(17)],
    }
}

pub(crate) fn regrant() -> Op {
    Op::Regrant {
        policy: POLICY,
        name: None,
        to: Reach::Listed,
        add: vec![Party::Account(56)],
        remove: Vec::new(),
    }
}

pub(crate) fn amend_item() -> Op {
    Op::AmendItem {
        program: files(),
        key: key(),
        name: "notes.md".into(),
        add: vec![Party::Account(56)],
        remove: vec![Party::Account(17)],
        like: None,
    }
}

pub(crate) fn set_item() -> Op {
    Op::SetItem {
        program: files(),
        key: key(),
        name: "notes.md".into(),
        write: Writers::Listed(vec![Party::Account(56)]),
        like: None,
    }
}

pub(crate) fn retire() -> Op {
    Op::Retire { policy: POLICY }
}

pub(crate) fn switch() -> Op {
    Op::Switch {
        from: POLICY,
        to: POLICY + 1,
    }
}

pub(crate) fn relink() -> Op {
    Op::Relink {
        program: files(),
        key: key(),
        policy: POLICY,
    }
}

pub(crate) fn transfer() -> Op {
    Op::Transfer {
        program: files(),
        key: key(),
        to: Party::Account(17),
    }
}

pub(crate) fn set_default() -> Op {
    Op::SetDefault {
        scope: Scope::Program(files()),
        policy: Some(POLICY),
    }
}

pub(crate) fn adopt() -> Op {
    Op::Adopt {
        items: vec![Adopted {
            key: key(),
            owner: me(),
            kind: Some("files.path".into()),
            rule: Rule::OwnerOnly,
        }],
    }
}

pub(crate) fn moved() -> Op {
    Op::Moved {
        from_key: key(),
        to_key: b"guarded//home/ada/old-notes\0\0".to_vec(),
    }
}

pub(crate) fn create_group() -> Op {
    Op::CreateGroup {
        name: "Launch".into(),
        manager: Party::Account(15),
        members: vec![15, 17, 18],
    }
}

pub(crate) fn edit_group() -> Op {
    Op::EditGroup {
        group: GROUP,
        name: "owners".into(),
        manager: Party::Group(GROUP),
    }
}

pub(crate) fn amend_group() -> Op {
    Op::AmendGroup {
        group: GROUP,
        name: Some("owners".into()),
        manager: None,
    }
}

pub(crate) fn set_members() -> Op {
    Op::SetMembers {
        group: GROUP,
        add: vec![21],
        remove: vec![99],
    }
}

pub(crate) fn create_for() -> Op {
    Op::CreateFor {
        owner: Party::Group(GROUP),
        name: "Members push".into(),
        write: Writers::Listed(vec![Party::Group(GROUP + 1)]),
    }
}

pub(crate) fn offer() -> Op {
    Op::Offer {
        to: "ducktape-industries/pages".into(),
    }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        to: "ducktape-industries/pages".into(),
    }
}

pub(crate) fn take() -> Op {
    Op::Take {
        from: files(),
        keys: vec![(key(), b"p/notes\0\0".to_vec())],
    }
}

pub(crate) fn watch() -> Op {
    Op::Watch { deliver: vec![54] }
}

pub(crate) fn watching() -> Query {
    Query::Watching {
        program: "ducktape-industries/forge".into(),
    }
}

pub(crate) fn name_owners() -> Op {
    Op::NameOwners { group: GROUP }
}

pub(crate) fn owners() -> Query {
    Query::Owners
}

pub(crate) fn group() -> Query {
    Query::Group { id: GROUP }
}

pub(crate) fn members() -> Query {
    Query::Members {
        group: GROUP,
        page: PageRequest::default(),
    }
}

pub(crate) fn in_group() -> Query {
    Query::InGroup {
        group: GROUP,
        account: 18,
    }
}

pub(crate) fn admits() -> Query {
    Query::Admits {
        policy: POLICY,
        account: 21,
    }
}

pub(crate) fn record() -> Query {
    Query::Record {
        program: files(),
        key: key(),
    }
}

pub(crate) fn effective() -> Query {
    Query::Effective {
        program: files(),
        key: key(),
    }
}

pub(crate) fn policy() -> Query {
    Query::Policy { id: POLICY }
}

pub(crate) fn policies() -> Query {
    Query::Policies {
        owner: me(),
        page: PageRequest::default(),
    }
}

pub(crate) fn linked() -> Query {
    Query::Linked {
        policy: POLICY,
        page: PageRequest::default(),
    }
}

pub(crate) fn switched_into() -> Query {
    Query::SwitchedInto {
        policy: POLICY,
        page: PageRequest::default(),
    }
}

pub(crate) fn groups() -> Query {
    Query::Groups {
        page: PageRequest::default(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![
            vec!["group".into(), GROUP.to_string()],
            vec!["policy".into(), POLICY.to_string()],
        ],
        page: PageRequest::first(20),
    })
}

pub(crate) fn defaults() -> Query {
    Query::Defaults {
        owner: me(),
        page: PageRequest::default(),
    }
}

pub(crate) fn open() -> Query {
    Query::Open { owner: me() }
}

pub(crate) fn only_me() -> Query {
    Query::OnlyMe { owner: me() }
}

pub(crate) fn revision() -> Query {
    Query::Revision { policy: POLICY }
}
