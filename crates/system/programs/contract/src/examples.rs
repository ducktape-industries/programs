//! A working value of each programs op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Holder, Op, PageRequest, Query};
use programs_role::examples as role;

const AT: u64 = 300_000;

fn chat() -> String {
    "ducktape-industries/chat".into()
}

pub(crate) fn before() -> Query {
    Query::Before {
        names: vec![chat()],
    }
}

pub(crate) fn land_as_one() -> Query {
    Query::LandAsOne
}

pub(crate) fn needs() -> Query {
    Query::Needs {
        page: PageRequest::default(),
    }
}

pub(crate) fn at() -> Query {
    Query::At(AT)
}

pub(crate) fn hooks() -> Query {
    Query::Hooks(AT)
}

pub(crate) fn owner() -> Query {
    Query::Owner(chat())
}

pub(crate) fn own_namespace() -> Op {
    Op::OwnNamespace {
        namespace: "yourteam".to_owned(),
        holder: Holder::Accounts(vec![17, 21]),
    }
}

pub(crate) fn standing() -> Query {
    Query::Standing {
        names: vec![chat()],
        at_height: 1,
    }
}

pub(crate) fn namespace() -> Query {
    Query::Namespace("yourteam".to_owned())
}

pub(crate) fn views_at() -> Query {
    Query::ViewsAt { at_height: AT }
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

fn one_change() -> (u64, crate::Step) {
    match role::schedule() {
        programs_role::Op::Schedule { blocks, changes } => (blocks, changes[0].clone()),
        other => panic!("schedule's example is {other:?}"),
    }
}

pub(crate) fn schedule_over_in() -> Op {
    let (
        blocks,
        crate::Step {
            change, expected, ..
        },
    ) = one_change();
    Op::ScheduleOverIn {
        blocks,
        change,
        expected,
    }
}

pub(crate) fn schedule_after() -> Op {
    let (
        height,
        crate::Step {
            change, expected, ..
        },
    ) = one_change();
    Op::ScheduleAfter {
        scheduled: crate::Scheduled { height, change },
        expected,
        after: vec!["identity".to_owned()],
    }
}

pub(crate) fn schedule_together() -> Op {
    let (blocks, step) = one_change();
    Op::ScheduleTogether {
        blocks,
        changes: vec![step],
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
