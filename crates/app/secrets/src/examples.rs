//! A working value of each secrets op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{Access, Algorithm, Op, PageRequest, Query, SecretKind};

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
