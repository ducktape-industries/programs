//! A working value of each forge-sync op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlobId, Carried, Code, Delivery, Op, PageRequest, Query, Shared};

fn code() -> Code {
    Code {
        blob: BlobId::Sha256([7; 32]),
        len: 1_048_576,
    }
}

pub(crate) fn mirror() -> Op {
    Op::Mirror {
        local: "harbor-menu-tools".into(),
        link: 3,
        repo: "menu-tools".into(),
    }
}

pub(crate) fn repoint() -> Op {
    Op::Repoint {
        local: "harbor-menu-tools".into(),
        link: 4,
        repo: "menu-tools".into(),
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn sync() -> Op {
    Op::Sync {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn compare() -> Op {
    Op::Compare {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn take() -> Op {
    Op::Take {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn unstage() -> Op {
    Op::Unstage {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn closed() -> Op {
    Op::Closed { link: 3 }
}

pub(crate) fn begin() -> Op {
    Op::Begin { n: 1 }
}

pub(crate) fn part() -> Op {
    Op::Part { n: 1, part: code() }
}

pub(crate) fn built() -> Op {
    Op::Built { n: 1 }
}

pub(crate) fn unpackable() -> Op {
    Op::Unpackable {
        n: 1,
        why: "repository menu-tools holds no commit 0123456789abcdef0123456789abcdef01234567"
            .into(),
    }
}

pub(crate) fn answered() -> Op {
    Op::Answered {
        local: "harbor-menu-tools".into(),
        ask: 1,
        delivery: Delivery {
            to: 3,
            seq: 4,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn carried() -> Op {
    Op::Carried {
        local: "harbor-menu-tools".into(),
        carried: Carried::example(),
    }
}

pub(crate) fn share() -> Op {
    Op::Share {
        network: [7; 32],
        repos: Shared::These(vec!["menu-tools".into()]),
        asked: None,
    }
}

pub(crate) fn decline() -> Op {
    Op::Decline {
        network: [7; 32],
        asked: 1,
    }
}

pub(crate) fn ask_owners() -> Op {
    Op::AskOwners {
        network: [7; 32],
        asked: 1,
    }
}

pub(crate) fn unshared() -> Op {
    Op::Unshared {
        link: 3,
        after: None,
    }
}

pub(crate) fn copy() -> Op {
    Op::Copy {
        network: [7; 32],
        repo: "menu-tools".into(),
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn end_copy() -> Op {
    Op::EndCopy {
        network: [7; 32],
        repo: "menu-tools".into(),
    }
}

pub(crate) fn publish() -> Op {
    Op::Publish {
        repo: "menu-tools".into(),
        branch: Some("main".into()),
    }
}

pub(crate) fn unpublished() -> Op {
    Op::Unpublished { after: None }
}

pub(crate) fn built_cut() -> Op {
    Op::BuiltCut {
        n: 1,
        cut: vec!["0123456789abcdef0123456789abcdef01234567".into()],
        from: "0123456789abcdef0123456789abcdef01234567".into(),
    }
}

pub(crate) fn one_mirror() -> Query {
    Query::Mirror {
        local: "harbor-menu-tools".into(),
    }
}

pub(crate) fn mirrors() -> Query {
    Query::Mirrors {
        page: PageRequest::default(),
    }
}

pub(crate) fn pack() -> Query {
    Query::Pack { n: 1 }
}

pub(crate) fn sharing() -> Query {
    Query::Sharing { network: [7; 32] }
}

pub(crate) fn published() -> Query {
    Query::Published {
        page: PageRequest::default(),
    }
}

pub(crate) fn copied() -> Query {
    Query::Copied {
        network: [7; 32],
        repo: "menu-tools".into(),
    }
}

fn a_switch() -> Vec<String> {
    let network = abi::hex(&[7; 32]);
    [
        crate::CODE,
        &network,
        "https",
        "net.example.org",
        "menu-tools",
    ]
    .map(str::to_owned)
    .to_vec()
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(store::labels::LinkPreviews {
        paths: vec![a_switch()],
        page: PageRequest::first(20),
    })
}

pub(crate) fn link_actions() -> Query {
    Query::LinkActions {
        path: a_switch(),
        reader: 7,
    }
}
