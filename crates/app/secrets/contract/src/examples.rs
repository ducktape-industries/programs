//! A working value of each secrets op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Access, For, Op, PageRequest, Query, SecretKind, SecretRef, To, Untaken, ValueRef};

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

pub(crate) fn set_access() -> Op {
    Op::SetAccess {
        name: "deploy-token".into(),
        access: Access {
            read: Some(121),
            sign: None,
            inject: None,
        },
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

pub(crate) fn store() -> Op {
    Op::Store {
        name: "github".into(),
        node: node(),
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn held() -> Op {
    let (owner, name) = github();
    Op::Held {
        secrets: vec![SecretRef { owner, name }],
        from: None,
    }
}

pub(crate) fn dropped() -> Op {
    let (owner, name) = github();
    Op::Dropped {
        secrets: vec![SecretRef { owner, name }],
    }
}

pub(crate) fn register() -> Op {
    Op::Register
}

pub(crate) fn unplaced() -> Op {
    let (owner, name) = github();
    Op::Unplaced {
        node: node(),
        secrets: vec![SecretRef { owner, name }],
    }
}

pub(crate) fn unplaced_holders() -> Query {
    Query::Unplaced { page: first_page() }
}

pub(crate) fn ask() -> Op {
    let (owner, name) = github();
    Op::Ask {
        owner,
        name,
        to: To::Device {
            recipient: [0x2a; 32],
        },
        why: For::Deliver,
    }
}

pub(crate) fn approve() -> Op {
    Op::Approve { id: 4 }
}

pub(crate) fn decline() -> Op {
    Op::Decline { id: 4 }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        id: 4,
        sealed: b"age-encryption.org/v1 ...".to_vec(),
    }
}

pub(crate) fn close() -> Op {
    Op::Close { id: 4 }
}

pub(crate) fn vault() -> Query {
    Query::Vault
}

pub(crate) fn holder() -> Query {
    let (owner, name) = github();
    Query::Holder { owner, name }
}

pub(crate) fn held_by() -> Query {
    Query::HeldBy {
        node: node(),
        page: first_page(),
    }
}

pub(crate) fn stored() -> Query {
    Query::Stored {
        node: node(),
        page: first_page(),
    }
}

pub(crate) fn one_ask() -> Query {
    Query::Ask { id: 4 }
}

pub(crate) fn asks() -> Query {
    Query::Asks {
        owner: 15,
        page: first_page(),
    }
}

pub(crate) fn follow() -> Op {
    let (owner, name) = github();
    Op::Follow { owner, name }
}

pub(crate) fn open_asks() -> Query {
    Query::OpenAsks {
        owner: 15,
        page: first_page(),
    }
}

pub(crate) fn asks_of() -> Query {
    Query::AsksOf {
        key: node(),
        page: first_page(),
    }
}

fn numbered() -> ValueRef {
    let (owner, name) = github();
    ValueRef {
        owner,
        name,
        value: 3,
    }
}

pub(crate) fn held_values() -> Op {
    Op::HeldValues {
        values: vec![numbered()],
        from: None,
    }
}

pub(crate) fn lost_values() -> Op {
    Op::LostValues {
        values: vec![numbered()],
    }
}

pub(crate) fn untaken_values() -> Op {
    Op::UntakenValues {
        values: vec![Untaken {
            value: numbered(),
            why: "the sealed value does not open".into(),
        }],
    }
}

pub(crate) fn unanswerable() -> Op {
    Op::Unanswerable {
        id: 4,
        why: "the value does not seal to the device's key".into(),
    }
}

pub(crate) fn deleted() -> Op {
    Op::Deleted {
        node: node(),
        values: vec![numbered()],
    }
}

pub(crate) fn waiting() -> Query {
    Query::Waiting {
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

pub(crate) fn value() -> Query {
    let (owner, name) = github();
    Query::Value { owner, name }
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
