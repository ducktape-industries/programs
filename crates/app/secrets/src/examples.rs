//! A working value of each secrets op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Access, Algorithm, For, Op, PageRequest, Query, SecretKind, SecretRef, To, Use};

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn create() -> Op {
    Op::Create {
        name: "apple-developer-id".into(),
        kind: SecretKind::Key(Algorithm::Rsa2048),
        label: "Developer ID Application".into(),
        access: Access {
            read: None,
            sign: Some(121),
            inject: None,
        },
    }
}

pub(crate) fn set_access() -> Op {
    Op::SetAccess {
        name: "deploy-token".into(),
        access: Access {
            read: None,
            sign: None,
            inject: Some(121),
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

fn inject_for() -> For {
    For::Inject {
        at: "egress/request/9031".into(),
        account: 17,
        dest: "egress/service/github-api".into(),
        pin: Some([0x2a; 32]),
    }
}

pub(crate) fn set_inject() -> Op {
    Op::SetInject {
        name: "github".into(),
        uses: vec![Use {
            dest: "egress/service/github-api".into(),
            pin: Some([0x2a; 32]),
        }],
        trusted: vec!["trusted".into()],
    }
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
        to: To::Node { key: node() },
        why: inject_for(),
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

pub(crate) fn inject() -> Query {
    let (owner, name) = github();
    Query::Inject { owner, name }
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

pub(crate) fn asks_of() -> Query {
    Query::AsksOf {
        key: node(),
        page: first_page(),
    }
}

pub(crate) fn judge() -> Query {
    let (owner, name) = github();
    Query::Judge {
        owner,
        name,
        to: To::Node { key: node() },
        why: inject_for(),
        from: node(),
    }
}

pub(crate) fn register() -> Op {
    Op::Register
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: "ask".into(),
        id: "0".into(),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: "ask".into(),
        id: "0".into(),
    }
}
