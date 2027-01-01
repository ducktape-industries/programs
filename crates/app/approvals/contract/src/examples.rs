//! A working value of each approvals op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use identity_role::Change;

use crate::{Called, Op, PageRequest, Query, Target};

pub(crate) fn ask() -> Op {
    Op::Ask {
        target: Target::Choice {
            program: "ducktape-industries/connect".into(),
            key: "7".into(),
            approve: vec![0],
            decline: vec![1],
        },
        why: "Claude at claude.ai asks to act on this network as an agent account of yours".into(),
        signers: vec![15],
    }
}

pub fn ask_from() -> Op {
    let why = [
        "Your profile will say \"Runs the harbor office\".",
        "You asked for that line in the chat this came from, and only you can change your profile.",
        "If you don't approve, it stays as it is.",
        "You can change it back at any time in your profile.",
    ];
    let line = "Runs the harbor office";
    let says_so = identity_role::Op::SetAccount {
        account: 15,
        changes: vec![Change::Bio(Some(line.to_owned()))],
    };
    Op::AskFrom {
        target: Target::Op {
            program: abi::role::IDENTITY.into(),
            payload: abi::encode(&says_so),
        },
        why: why.join("\n"),
        signers: vec![15],
        from: "duck://example-0a1b2c3d/@ducktape-industries/chat/minutes/42".into(),
    }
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

pub(crate) fn pass_on() -> Op {
    Op::PassOn { n: 1, to: vec![18] }
}

pub(crate) fn ran_as() -> Op {
    let called = Called {
        program: "ducktape-industries/chat".into(),
        path: vec!["minutes".into()],
        name: "#minutes".into(),
    };
    Op::RanAs {
        n: 1,
        called: vec![called],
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

pub(crate) fn link_origins() -> Query {
    Query::LinkOrigins(::store::labels::LinkPreviews {
        paths: vec![vec!["1".into()]],
        page: PageRequest::default(),
    })
}

pub(crate) fn numbered() -> Query {
    Query::Numbered {
        requests: vec![1, 2],
        page: PageRequest::default(),
    }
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
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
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

pub(crate) fn voted() -> Op {
    Op::Voted {
        role: "programs".into(),
        op: vec![0],
        came: crate::VoteCame::GoesOn(awaits_role::AwaitedCall {
            program: "programs".into(),
            ticket: 81,
        }),
    }
}

pub(crate) fn link_glances() -> Query {
    Query::LinkGlances(::store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: PageRequest::default(),
    })
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["12".into()]],
        page: PageRequest::default(),
    })
}

pub(crate) fn choice() -> Query {
    Query::Choice {
        program: "ducktape-industries/connect".into(),
        key: "7".into(),
    }
}

pub(crate) fn asks() -> Query {
    Query::Asks(notifier_trait::PanelsFor {
        account: 18,
        rows: 20,
    })
}

pub(crate) fn panels() -> Query {
    Query::Panels(notifier_trait::PanelsFor {
        account: 18,
        rows: 3,
    })
}

pub fn ask_decision() -> Op {
    use crate::{Decision, Point, Side, Undo};
    let point = Point {
        asks: None,
        today: "The desk opens at nine. The first ferry arrives at eight.".into(),
        yes: Side { says: "Open at eight".into(), does: "I'll put the early shift on the rota from Monday. The first passengers can check in at once.".into() },
        no: Side { says: "Keep nine".into(), does: "The rota stays as it is. Early passengers wait an hour.".into() },
        costs: Some("One more paid hour each weekday.".into()),
        undo: Undo::Can { how: "Change next week's rota back before Friday.".into() },
        recommends_yes: true,
        why: "Half our passengers come on the first ferry.".into(),
        pictures: vec![],
    };
    Op::AskDecision {
        asks: "Open the desk an hour earlier on weekdays?".into(),
        decision: Decision {
            about: "duck://example-0a1b2c3d/@ducktape-industries/task/7".into(),
            points: vec![point],
            instead_of: None,
        },
        signers: vec![15],
        from: "duck://example-0a1b2c3d/@ducktape-industries/chat/minutes/42".into(),
    }
}

pub(crate) fn answer_decision() -> Op {
    Op::AnswerDecision {
        n: 1,
        answer: crate::DecisionAnswer::single(true),
    }
}

pub(crate) fn answered_at() -> Op {
    Op::AnsweredAt {
        n: 1,
        at: "duck://example-0a1b2c3d/@ducktape-industries/chat/minutes/43".into(),
    }
}

pub(crate) fn decision_context() -> Query {
    Query::DecisionContext { n: 1 }
}

pub(crate) fn request() -> Query {
    Query::Request { n: 1 }
}
pub(crate) fn answers() -> Query {
    Query::Answers {
        signer: 15,
        page: PageRequest::default(),
    }
}
pub(crate) fn sent_by() -> Query {
    Query::SentBy {
        by: 21,
        page: PageRequest::default(),
    }
}
