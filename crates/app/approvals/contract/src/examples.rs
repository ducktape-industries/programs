//! A working value of each approvals op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Query, Target};

pub(crate) fn ask() -> Op {
    Op::Ask {
        target: Target::Op {
            program: "ducktape-industries/files".into(),
            payload: vec![0],
        },
        why: "Let tech write /home/ada/notes".into(),
        signers: vec![15],
    }
}

pub(crate) fn approve() -> Op {
    Op::Approve { n: 1 }
}

pub(crate) fn decline() -> Op {
    Op::Decline { n: 1 }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw { n: 1 }
}

pub(crate) fn ran() -> Op {
    Op::Ran { n: 1 }
}

pub(crate) fn index_history() -> Op {
    Op::IndexHistory {
        page: PageRequest::default(),
    }
}

pub(crate) fn settle() -> Op {
    Op::Settle {
        key: "7".into(),
        by: 15,
        approved: true,
    }
}

pub(crate) fn withdraw_choice() -> Op {
    Op::WithdrawChoice { key: "7".into() }
}

pub(crate) fn approval() -> Query {
    Query::Approval { n: 1 }
}

pub(crate) fn waiting() -> Query {
    Query::Waiting {
        signer: 15,
        page: PageRequest::default(),
    }
}

pub(crate) fn waiting_for() -> Query {
    Query::WaitingFor {
        signer: 15,
        page: PageRequest::default(),
    }
}

pub(crate) fn decided() -> Op {
    Op::Decided {
        role: "programs".into(),
        op: vec![0],
        refused: None,
    }
}

pub(crate) fn asked() -> Query {
    Query::Asked {
        by: 21,
        page: PageRequest::default(),
    }
}

pub(crate) fn history() -> Query {
    Query::History {
        signer: 15,
        page: PageRequest::default(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["1".into()]],
        page: PageRequest::default(),
    })
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec!["1".into()],
        lines: 5,
    }
}

pub(crate) fn link_actions() -> Query {
    Query::LinkActions {
        path: vec!["1".into()],
        reader: 15,
    }
}

pub(crate) fn link_status() -> Query {
    Query::LinkStatus {
        path: vec!["1".into()],
    }
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![vec!["1".into()]],
        page: PageRequest::default(),
    })
}

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::OBJECT, "12").expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Mention,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}
