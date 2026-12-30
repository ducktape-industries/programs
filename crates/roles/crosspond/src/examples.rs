//! A working value of each op and query of the crosspond role, as an agent writes it.
use abi::NetworkId;
use abi::carrier::crosspond::LinkId;

use crate::{Op, Query};

const NETWORK: NetworkId = [7; 32];
const LINK: LinkId = 2;

pub fn close() -> Op {
    Op::Close { link: LINK }
}

pub fn send() -> Op {
    Op::Send {
        to: LINK,
        port: "forge".into(),
        op: vec![24, 0],
        deadline: None,
    }
}

pub fn bring_card() -> Op {
    Op::BringCard {
        account: 18,
        after: None,
    }
}

pub fn seek() -> Op {
    Op::Seek { network: NETWORK }
}

pub fn close_all() -> Op {
    Op::CloseAll
}

pub fn open_like() -> Op {
    Op::OpenLike {
        role: "crosspond/market".into(),
        like: vec!["crosspond/shop".into()],
    }
}

pub fn link() -> Query {
    Query::Link { link: LINK }
}

pub fn status() -> Query {
    Query::Status { to: LINK, seq: 1 }
}

pub fn holder() -> Query {
    Query::Holder
}

pub fn to() -> Query {
    Query::To {
        network: NETWORK,
        after: None,
        limit: Some(8),
    }
}

pub fn meets() -> Query {
    Query::Meets { link: LINK }
}

pub fn links() -> Query {
    Query::Links {
        after: None,
        limit: Some(8),
    }
}

pub fn untold() -> Query {
    Query::Untold {
        after: None,
        limit: Some(8),
    }
}

pub fn unlinked() -> Query {
    Query::Unlinked { network: NETWORK }
}
