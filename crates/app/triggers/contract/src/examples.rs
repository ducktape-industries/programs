//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use scheduler_role::RunRefused;
use store::PageRequest;
use store::ends::LinkEnds;
use store::labels::LinkPreviews;
use store::standings::LinkStandings;

use crate::{Asks, Is, Layer, Op, Part, Query, Question, Span, Terms, Than, TriggerId};

const REFUSED: TriggerId = 7;

fn page() -> PageRequest {
    PageRequest::first(20)
}

fn paths() -> Vec<Vec<String>> {
    vec![vec!["7".into()], vec!["7-2".into()]]
}

pub fn refused_often() -> Terms {
    let over = |than: Than| Part {
        figure: "ops-refused".into(),
        span: Span::Hour,
        is: Is::Over(than),
    };
    Terms {
        words: "An op of a program is refused again and again".into(),
        why: "Somebody or something sends what its program does not take. Over an ordinary hour no op is refused more than 6 times, nor more than one in twelve."
            .into(),
        when: vec![
            over(Than::Number(20)),
            over(Than::ShareOf {
                figure: "ops".into(),
                millionths: 200_000,
            }),
        ],
        things: Vec::new(),
        except: Vec::new(),
        readings: 2,
        wake: vec![7, 12],
    }
}

pub(crate) fn set() -> Op {
    Op::Set {
        terms: refused_often(),
        in_place_of: None,
    }
}

pub(crate) fn group() -> Op {
    Op::Group {
        triggers: vec![7, 9],
        group: Some("Orders".into()),
    }
}

pub(crate) fn set_for() -> Op {
    Op::SetFor {
        question: Question {
            layer: Layer::Program,
            asks: Asks::Fails,
        },
        terms: refused_often(),
        in_place_of: None,
    }
}

pub(crate) fn end() -> Op {
    Op::End { trigger: REFUSED }
}

pub(crate) fn found() -> Op {
    Op::Found {
        trigger: REFUSED,
        firing: 2,
        what: "The till asked acme/orders for an op its new version does not have. Put the till's settings back to the op it has, and nothing was refused since 14:20."
            .into(),
    }
}

pub(crate) fn judge() -> Op {
    Op::Judge {
        figure: "ops-refused".into(),
    }
}

pub(crate) fn judge_refused() -> Op {
    Op::JudgeRefused {
        figure: "ops-refused".into(),
        refused: RunRefused {
            entry: 4120,
            refusal: abi::Refusal::new("not_found", "there is no figure ops"),
        },
    }
}

pub(crate) fn triggers() -> Query {
    Query::Triggers { page: page() }
}

pub(crate) fn ended() -> Query {
    Query::Ended { page: page() }
}

pub(crate) fn trigger() -> Query {
    Query::Trigger { trigger: REFUSED }
}

pub(crate) fn firings() -> Query {
    Query::Firings {
        trigger: None,
        page: page(),
    }
}

pub(crate) fn firing() -> Query {
    Query::Firing {
        trigger: REFUSED,
        firing: 2,
    }
}

pub(crate) fn crossings() -> Query {
    Query::Crossings {
        trigger: REFUSED,
        firing: 2,
        page: page(),
    }
}

pub(crate) fn longest_unjudged() -> Query {
    Query::LongestUnjudged
}

pub(crate) fn listed() -> Query {
    Query::Listed { page: page() }
}

pub(crate) fn judged() -> Query {
    Query::Judged {
        triggers: vec![REFUSED, 9],
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(LinkStandings {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(LinkEnds {
        paths: paths(),
        page: page(),
    })
}
