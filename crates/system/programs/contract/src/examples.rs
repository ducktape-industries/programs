//! A working value of each programs op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Change, Entry, Holder, Op, PageRequest, Query, Scheduled};

const AT: u64 = 300_000;
// Gone by on every network in use: an op sent as the example stands is refused at once, naming
// ScheduleOverIn, where a height to come would keep the change waiting for days.
const GONE_BY: u64 = 60;

fn chat() -> String {
    "ducktape-industries/chat".into()
}

fn set_chat() -> Change {
    Change::Set(Entry {
        program: chat(),
        code: abi::BlobId::Sha256([0; 32]),
        params: Vec::new(),
    })
}

fn set_chat_at_a_height() -> Scheduled {
    Scheduled {
        height: GONE_BY,
        change: set_chat(),
    }
}

pub(crate) fn schedule_over() -> Op {
    Op::ScheduleOver {
        scheduled: set_chat_at_a_height(),
        expected: Some(abi::BlobId::Sha256([1; 32])),
    }
}

pub(crate) fn schedule_over_in() -> Op {
    Op::ScheduleOverIn {
        blocks: crate::NOTICE,
        change: set_chat(),
        expected: Some(abi::BlobId::Sha256([1; 32])),
    }
}

pub(crate) fn schedule_after() -> Op {
    Op::ScheduleAfter {
        scheduled: set_chat_at_a_height(),
        expected: Some(abi::BlobId::Sha256([1; 32])),
        after: vec!["identity".to_owned()],
    }
}

pub(crate) fn schedule_together() -> Op {
    Op::ScheduleTogether {
        blocks: crate::NOTICE,
        changes: vec![crate::Step {
            change: set_chat(),
            expected: Some(abi::BlobId::Sha256([1; 32])),
            after: vec!["identity".to_owned()],
        }],
    }
}

pub(crate) fn before() -> Query {
    Query::Before {
        names: vec![chat()],
    }
}

pub(crate) fn needs() -> Query {
    Query::Needs {
        page: PageRequest::default(),
    }
}

pub(crate) fn cancel() -> Op {
    Op::Cancel {
        height: AT,
        program: chat(),
    }
}

pub(crate) fn own() -> Op {
    Op::Own {
        program: chat(),
        holder: Holder::Accounts(vec![17, 21]),
    }
}

pub(crate) fn at() -> Query {
    Query::At(AT)
}

pub(crate) fn scheduled() -> Query {
    Query::Scheduled {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn program() -> Query {
    Query::Program(chat())
}

pub(crate) fn roles() -> Query {
    Query::Roles
}

pub(crate) fn hooks() -> Query {
    Query::Hooks(AT)
}

pub(crate) fn roster() -> Query {
    Query::Roster
}

pub(crate) fn sources() -> Query {
    Query::Sources
}

pub(crate) fn sections() -> Query {
    Query::Sections {
        page: Default::default(),
    }
}

pub(crate) fn owner() -> Query {
    Query::Owner(chat())
}

pub(crate) fn own_namespace() -> Op {
    Op::OwnNamespace {
        namespace: "ducktape-industries".to_owned(),
        holder: Holder::Accounts(vec![17, 21]),
    }
}

pub(crate) fn let_update() -> Op {
    Op::LetUpdate {
        account: 41,
        may: true,
    }
}

pub(crate) fn may_update() -> Query {
    Query::MayUpdate { account: 41 }
}

pub(crate) fn standing() -> Query {
    Query::Standing {
        names: vec![chat()],
        at_height: 1,
    }
}

pub(crate) fn namespace() -> Query {
    Query::Namespace("ducktape-industries".to_owned())
}

pub(crate) fn programs_at() -> Query {
    Query::ProgramsAt { at_height: AT }
}

pub(crate) fn views_at() -> Query {
    Query::ViewsAt { at_height: AT }
}

pub(crate) fn hooks_at() -> Query {
    Query::HooksAt { at_height: AT }
}

pub(crate) fn renames() -> Query {
    Query::Renames(AT)
}

pub(crate) fn lands() -> Query {
    Query::Lands(AT)
}

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn programs() -> Query {
    Query::Programs { page: first_page() }
}

pub(crate) fn views() -> Query {
    Query::Views { page: first_page() }
}

pub(crate) fn carried() -> Query {
    Query::Carried {
        section: "ducktape.tools".to_owned(),
        page: first_page(),
    }
}

pub(crate) fn written() -> Query {
    Query::Written {
        code: abi::BlobId::Sha256([7; 32]),
    }
}

pub(crate) fn link_previews() -> Query {
    let named = ["program", "ducktape-industries", "rank"];
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![named.map(str::to_owned).to_vec()],
        page: PageRequest::first(20),
    })
}

pub(crate) fn carried_by() -> Query {
    Query::CarriedBy {
        program: chat(),
        sections: vec!["ducktape.guide".to_owned()],
    }
}

pub(crate) fn fold() -> Op {
    Op::Fold
}

pub(crate) fn preparations() -> Query {
    Query::Preparations {
        page: PageRequest::default(),
    }
}

pub(crate) fn landed() -> Query {
    Query::Landed {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn unlanded() -> Query {
    Query::Unlanded {
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["program".into(), "notes".into()]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}
