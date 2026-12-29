//! A working value of each workspace op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Child, Filing, Hooks, Op, PageRequest, Parent, Query, Registration, Spot, Tags};

pub(crate) fn create_folder() -> Op {
    Op::CreateFolder {
        name: "Onboarding".into(),
        description: "Getting a new person from invite to their first message".into(),
        parent: None,
        spot: Spot::Last,
    }
}

pub(crate) fn rename_folder() -> Op {
    Op::RenameFolder {
        folder: 3,
        name: "Onboarding and invites".into(),
    }
}

pub(crate) fn describe_folder() -> Op {
    Op::DescribeFolder {
        folder: 3,
        description: "Invites, the first run and the first message".into(),
    }
}

pub(crate) fn move_folder() -> Op {
    Op::MoveFolder {
        folder: 3,
        parent: Some(1),
        spot: Spot::After(Child::Folder(2)),
    }
}

pub(crate) fn delete_folder() -> Op {
    Op::DeleteFolder { folder: 3 }
}

pub(crate) fn file() -> Op {
    Op::File {
        filings: vec![
            Filing {
                address: "@ducktape-industries/chat/general".into(),
                parent: Parent::Folder(3),
                spot: Spot::Last,
            },
            Filing {
                address: "@ducktape-industries/pages/7".into(),
                parent: Parent::Folder(3),
                spot: Spot::First,
            },
        ],
    }
}

pub(crate) fn file_kept() -> Op {
    Op::FileKept {
        filings: vec![Filing {
            address: "@ducktape-industries/pages/9".into(),
            parent: Parent::Entry("@ducktape-industries/pages/7".into()),
            spot: Spot::Last,
        }],
    }
}

pub(crate) fn unfile() -> Op {
    Op::Unfile {
        addresses: vec!["@ducktape-industries/pages/7".into()],
    }
}

pub(crate) fn unfile_kept() -> Op {
    Op::UnfileKept {
        addresses: vec!["@ducktape-industries/pages/9".into()],
    }
}

pub(crate) fn bring_back() -> Op {
    Op::BringBack {
        address: "@ducktape-industries/pages/9".into(),
    }
}

pub(crate) fn file_by_path() -> Op {
    Op::FileByPath {
        address: "@ducktape-industries/chat/summer-launch".into(),
        folders: vec!["Launch".into(), "Rooms".into()],
    }
}

pub(crate) fn level() -> Query {
    Query::Level {
        parent: Parent::Top,
        page: PageRequest {
            after: None,
            limit: Some(50),
        },
    }
}

pub(crate) fn where_filed() -> Query {
    Query::Where {
        addresses: vec![
            "@ducktape-industries/chat/general".into(),
            "@ducktape-industries/pages/7".into(),
        ],
    }
}

pub(crate) fn folder() -> Query {
    Query::Folder { folder: 3 }
}

pub(crate) fn holds() -> Query {
    Query::Holds {
        addresses: vec![
            "@ducktape-industries/pages/8".into(),
            "@ducktape-industries/chat/general".into(),
        ],
    }
}

pub(crate) fn is_ungrouped() -> Query {
    Query::IsUngrouped {
        addresses: vec![
            "@ducktape-industries/pages/8".into(),
            "@ducktape-industries/chat/general".into(),
        ],
    }
}

pub(crate) fn trails() -> Query {
    Query::Trails {
        addresses: vec![
            "@ducktape-industries/pages/9".into(),
            "@ducktape-industries/chat/general".into(),
        ],
    }
}

pub(crate) fn register_made() -> Op {
    Op::RegisterMade {
        address: "@ducktape-industries/pages/9".into(),
        by: 18,
        parent: Parent::Entry("@ducktape-industries/pages/7".into()),
    }
}

pub(crate) fn register() -> Op {
    Op::Register {
        resources: vec![
            Registration {
                address: "@ducktape-industries/chat/design".into(),
                members: vec![],
                under: None,
            },
            Registration {
                address: "@ducktape-industries/chat/dm-7-8".into(),
                members: vec![7, 8],
                under: None,
            },
        ],
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        addresses: vec!["@ducktape-industries/pages/7".into()],
    }
}

pub(crate) fn registers_all() -> Op {
    Op::RegistersAll
}

pub(crate) fn sweep() -> Op {
    Op::Sweep {
        program: "ducktape-industries/pages".into(),
        page: PageRequest {
            after: None,
            limit: Some(50),
        },
    }
}

pub(crate) fn moved() -> Op {
    Op::Moved {
        moves: vec![(
            "@ducktape-industries/files/shared/launch/draft.md".into(),
            "@ducktape-industries/files/shared/launch/plan.md".into(),
        )],
    }
}

pub(crate) fn ungrouped() -> Query {
    Query::Ungrouped {
        program: "ducktape-industries/task".into(),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn personal() -> Query {
    Query::Personal {
        account: 18,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn create_kept() -> Op {
    Op::CreateKept {
        name: "Personal Workspace".into(),
        description: "What I alone read".into(),
        spot: Spot::Last,
    }
}

pub(crate) fn keep() -> Op {
    Op::Keep {
        hooks: Hooks {
            alone: Tags {
                query: 31,
                reply: 30,
            },
            kept: 20,
        },
    }
}

pub(crate) fn kept() -> Query {
    Query::Kept {
        children: vec![
            Child::Folder(4),
            Child::Entry("@ducktape-industries/pages/7".into()),
        ],
    }
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "design".into(),
        page: PageRequest::first(20),
    })
}

pub(crate) fn whole_level() -> Query {
    Query::WholeLevel {
        parent: Parent::Folder(4),
        page: PageRequest::first(50),
    }
}

pub(crate) fn emptying() -> Query {
    Query::Emptying {
        folder: 4,
        by: 18,
        page: PageRequest::first(100),
    }
}
