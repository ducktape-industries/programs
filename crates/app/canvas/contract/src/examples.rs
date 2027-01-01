//! A working value of each canvas op and query, as `#[tool_op]` and `#[tool_query]` name them.
use crate::*;

const CANVAS: &str = "/shared/design/till.grida";

fn drawing() -> Drawing {
    Drawing {
        canvas: CANVAS.into(),
        frames: Some(vec!["till-dark".into()]),
        steps: vec![Step::Add {
            name: "undo".into(),
            what: What::Button {
                words: "Undo".into(),
                kind: Some(ButtonKind::Outline),
                width: None,
                icon: None,
            },
            at: Place::Under(Beside {
                node: "receipt".into(),
                gap: 16,
                align: None,
            }),
        }],
        said: Some("a button under the receipt".into()),
    }
}

pub(crate) fn draw() -> Op {
    Op::Draw(drawing())
}

pub(crate) fn take_back() -> Op {
    Op::TakeBack { edit: 12 }
}

pub(crate) fn look() -> Query {
    Query::Look {
        canvas: CANVAS.into(),
        node: Some("till-dark".into()),
        deep: None,
        page: None,
    }
}

pub(crate) fn cover() -> Query {
    Query::Cover {
        canvas: CANVAS.into(),
        on: None,
    }
}

pub(crate) fn edits() -> Query {
    Query::Edits {
        canvas: CANVAS.into(),
        page: PageRequest::first(20),
    }
}

pub(crate) fn work() -> Query {
    Query::Work {
        asked: Asked::Draw {
            drawing: drawing(),
            stem: "drawn-7".into(),
        },
    }
}
