//! A working value of each secrets op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Access, BlobId, MovedCopy, Op, PageRequest, Query, SealedCopy, SecretKind, ValueRef};

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn create() -> Op {
    Op::Create {
        name: "deploy-token".into(),
        kind: SecretKind::Value,
        label: "Deploy token".into(),
        access: Access::default(),
    }
}

pub(crate) fn relabel() -> Op {
    Op::Relabel {
        name: "deploy-token".into(),
        label: "Deploy token (rotated)".into(),
    }
}

pub(crate) fn remove() -> Op {
    Op::Remove {
        name: "deploy-token".into(),
    }
}

pub(crate) fn offer() -> Op {
    Op::Offer {
        name: "deploy-token".into(),
        accounts: vec![66],
    }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw {
        name: "deploy-token".into(),
        accounts: vec![66],
    }
}

pub(crate) fn secret() -> Query {
    Query::Ref {
        owner: 21,
        name: "deploy-token".into(),
    }
}

pub(crate) fn refs() -> Query {
    Query::Refs {
        owner: 21,
        page: first_page(),
    }
}

pub(crate) fn offered() -> Query {
    Query::Offered {
        account: 66,
        page: first_page(),
    }
}

pub(crate) fn offered_to() -> Query {
    Query::OfferedTo {
        owner: 21,
        name: "deploy-token".into(),
        page: first_page(),
    }
}

fn node() -> Vec<u8> {
    vec![0x7d; 32]
}

fn github() -> (u64, String) {
    (15, "github".into())
}

pub(crate) fn node_lost() -> Op {
    Op::Lost {
        node: node(),
        limit: 100,
    }
}

pub(crate) fn follow() -> Op {
    let (owner, name) = github();
    Op::Follow { owner, name }
}

fn numbered() -> ValueRef {
    let (owner, name) = github();
    ValueRef {
        owner,
        name,
        value: 3,
    }
}

pub(crate) fn lost_values() -> Op {
    Op::LostValues {
        values: vec![numbered()],
    }
}

pub(crate) fn deleted() -> Op {
    Op::Deleted {
        node: node(),
        values: vec![numbered()],
    }
}

pub(crate) fn sealed() -> Query {
    Query::Sealed {
        node: node(),
        page: first_page(),
    }
}

pub(crate) fn values() -> Query {
    Query::Values {
        node: node(),
        page: first_page(),
    }
}

pub(crate) fn deleting() -> Query {
    Query::Deleting {
        node: node(),
        page: first_page(),
    }
}

/// deploy-token of account 18, let read to account 66: borsh of ((18, "deploy-token"), 66), in hex.
const SHOWN: &str = "12000000000000000c0000006465706c6f792d746f6b656e4200000000000000";

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::READER, SHOWN).expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 66,
            reason: Reason::Defined(crate::LET_IN.into()),
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(18),
            cause: Cause::Direct,
            height: 1200,
        })),
    }
}

pub(crate) fn shared() -> Query {
    Query::Shared {
        account: 66,
        page: first_page(),
    }
}

pub(crate) fn may_read() -> Query {
    Query::MayRead {
        owner: 18,
        name: "deploy-token".into(),
        account: 66,
    }
}

const ACCOUNT_KEY: [u8; 32] = [0x5b; 32];

pub(crate) fn set_key() -> Op {
    Op::SetKey {
        account_key: ACCOUNT_KEY,
        public: vec![0x2a; 1216],
        signature: vec![0x3c; 64],
    }
}

fn sealed_to(reader: u64) -> SealedCopy {
    SealedCopy {
        reader,
        account_key: ACCOUNT_KEY,
        blob: BlobId::Sha256([0x11; 32]),
    }
}

pub(crate) fn put() -> Op {
    Op::Put {
        name: "github".into(),
        over: Some(3),
        copies: vec![sealed_to(15), sealed_to(18)],
    }
}

pub(crate) fn hand() -> Op {
    let (owner, name) = github();
    Op::Hand {
        owner,
        name,
        value: 4,
        copies: vec![sealed_to(66)],
    }
}

pub(crate) fn moved() -> Op {
    let (owner, name) = github();
    Op::Moved {
        owner,
        name,
        value: 3,
        copies: vec![MovedCopy {
            reader: 15,
            account_key: ACCOUNT_KEY,
            sealed: vec![0x4d; 1392],
        }],
    }
}

pub(crate) fn tell_owners() -> Op {
    Op::TellOwners {
        account: 66,
        after: None,
    }
}

pub(crate) fn keys() -> Query {
    Query::Keys {
        accounts: vec![15, 18, 66],
    }
}

pub(crate) fn copy() -> Query {
    let (owner, name) = github();
    Query::Copy {
        owner,
        name,
        reader: 18,
    }
}

pub(crate) fn standing() -> Query {
    let (owner, name) = github();
    Query::Standing {
        owner,
        name,
        page: first_page(),
    }
}

pub(crate) fn owed() -> Query {
    Query::Owed {
        account: 15,
        page: first_page(),
    }
}

pub(crate) fn owed_at() -> Query {
    Query::OwedAt { account: 15 }
}
