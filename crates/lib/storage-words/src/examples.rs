// A working value of each op and query, for an agent to edit.
use crate::{Label, Op, Query, Setting};

const LABEL: Label = [0; 32];

fn node() -> Vec<u8> {
    vec![0; 32]
}

pub(crate) fn set() -> Op {
    Op::Set {
        node: node(),
        settings: vec![("folder".into(), Setting::Plain("bodies".into()))],
    }
}

pub(crate) fn drop_place() -> Op {
    Op::Drop { node: node() }
}

pub(crate) fn tried() -> Op {
    Op::Tried {
        settings: [0; 32],
        label: Some(LABEL),
        why: None,
    }
}

pub(crate) fn stand() -> Op {
    Op::Stand {
        label: LABEL,
        stopped: Some("the disk is not mounted".into()),
    }
}

pub(crate) fn offer() -> Op {
    Op::Offer
}

pub(crate) fn form() -> Query {
    Query::Form
}

pub(crate) fn place() -> Query {
    Query::Place { node: node() }
}
