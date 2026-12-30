//! A working value of each op and query, as its description shows it.
use crate::{Motion, Op, PageRequest, Query, WhichComputers, WhichVotes};

const KEY: [u8; 32] = [7; 32];

fn open_the_door(open: bool) -> Motion {
    Motion::Door { open }
}

pub fn leave() -> Op {
    Op::Leave
}

pub fn vote() -> Op {
    Op::Vote(open_the_door(false))
}

pub fn set_halo() -> Op {
    Op::SetHalo {
        halo: "node.example:9100".into(),
    }
}

pub fn clear_halo() -> Op {
    Op::ClearHalo
}

pub fn withdraw_invite() -> Op {
    Op::WithdrawInvite { nonce: [7; 16] }
}

pub fn unvote() -> Op {
    Op::Unvote(open_the_door(true))
}

pub fn vote_since() -> Op {
    Op::VoteSince {
        motion: open_the_door(true),
        since: 5_820_000,
    }
}

pub fn propose() -> Op {
    Op::Propose {
        motion: open_the_door(true),
        note: "Anyone can then add a computer without an invite.".into(),
        from: None,
    }
}

pub fn taken_out() -> Op {
    Op::TakenOut { key: KEY.to_vec() }
}

pub fn core() -> Query {
    Query::Core { version: 2 }
}

pub fn protocol_at() -> Query {
    Query::ProtocolAt { height: 1200 }
}

pub fn decision() -> Query {
    Query::Decision {
        motion: Motion::Role {
            role: "programs".into(),
            op: vec![0],
        },
    }
}

pub fn waiting() -> Query {
    Query::Waiting {
        page: PageRequest::default(),
    }
}

pub fn decisions() -> Query {
    Query::Decisions
}

pub fn turns() -> Query {
    Query::Turns
}

pub fn computers() -> Query {
    Query::Computers {
        of: WhichComputers::All,
        page: PageRequest::default(),
    }
}

pub fn voters() -> Query {
    Query::Voters
}

pub fn votes() -> Query {
    Query::Votes {
        of: WhichVotes::Open,
        page: PageRequest::default(),
    }
}

pub fn settings() -> Query {
    Query::Settings { at_height: None }
}
