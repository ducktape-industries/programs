// A working value of each op and query, for an agent to edit.
use crate::{Label, Op, Query, Setting};

const LABEL: Label = [9; 32];

fn node() -> Vec<u8> {
    vec![7; 32]
}

pub(crate) fn set() -> Op {
    Op::Set {
        node: node(),
        settings: vec![("folder".into(), Setting::Plain("archive".into()))],
    }
}

pub(crate) fn drop_place() -> Op {
    Op::Drop { node: node() }
}

pub(crate) fn tried() -> Op {
    Op::Tried {
        settings: [5; 32],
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

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: node(),
        limit: 100,
    }
}

pub(crate) fn form() -> Query {
    Query::Form
}

pub(crate) fn place() -> Query {
    Query::Place { node: node() }
}
