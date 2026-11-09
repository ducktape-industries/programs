//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use ::program::Principal;

use crate::{Op, Query, Rule};

pub(crate) fn watched() -> Op {
    Op::Watched(forge::Watched::Closed {
        repo: "project".into(),
        n: 7,
        by: Principal::Account(21),
    })
}

pub(crate) fn set_rules() -> Op {
    Op::SetRules {
        rules: vec![Rule {
            branch: "issue-{}/".into(),
            room: "issue-{}".into(),
        }],
    }
}

pub(crate) fn set_reporters() -> Op {
    Op::SetReporters {
        reporters: vec![Principal::Account(37)],
    }
}

pub(crate) fn reporters() -> Query {
    Query::Reporters
}

pub(crate) fn rules() -> Query {
    Query::Rules
}

pub(crate) fn mirrored() -> Query {
    Query::Mirrored {
        page: store::PageRequest::default(),
    }
}

pub(crate) fn room() -> Query {
    Query::Room {
        repo: "project".into(),
        n: 7,
    }
}

pub(crate) fn index_rooms() -> Op {
    Op::IndexRooms { limit: 200 }
}

pub(crate) fn room_changes() -> Query {
    Query::RoomChanges {
        rooms: vec!["j-7".into()],
        page: store::PageRequest::default(),
    }
}

pub(crate) fn own_room() -> Query {
    Query::OwnRoom {
        repo: "project".into(),
        n: 7,
    }
}

pub(crate) fn change_of_room() -> Query {
    Query::ChangeOfRoom {
        room: "forge:project:7".into(),
    }
}

pub(crate) fn branch_room() -> Query {
    Query::BranchRoom {
        branch: "j-7/fix".into(),
    }
}

pub(crate) fn status_room() -> Query {
    Query::StatusRoom {
        repo: "project".into(),
        commit: "1".repeat(40),
        reporter: ::program::Principal::Account(37),
    }
}
