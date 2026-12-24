//! A working value of each forge-sync op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlobId, Carried, Code, Delivery, Op, PageRequest, Query};

fn code() -> Code {
    Code {
        blob: BlobId::Sha256([7; 32]),
        len: 1_048_576,
    }
}

pub(crate) fn mirror() -> Op {
    Op::Mirror {
        local: "upstream-programs".into(),
        link: 1,
        repo: "programs".into(),
    }
}

pub(crate) fn repoint() -> Op {
    Op::Repoint {
        local: "upstream-programs".into(),
        link: 2,
        repo: "programs".into(),
    }
}

pub(crate) fn end() -> Op {
    Op::End {
        local: "upstream-programs".into(),
    }
}

pub(crate) fn sync() -> Op {
    Op::Sync {
        local: "upstream-programs".into(),
    }
}

pub(crate) fn compare() -> Op {
    Op::Compare {
        local: "upstream-programs".into(),
    }
}

pub(crate) fn take() -> Op {
    Op::Take {
        local: "upstream-programs".into(),
    }
}

pub(crate) fn unstage() -> Op {
    Op::Unstage {
        local: "upstream-programs".into(),
    }
}

pub(crate) fn closed() -> Op {
    Op::Closed { link: 1 }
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
        why: "repository programs holds no commit 0123456789abcdef0123456789abcdef01234567".into(),
    }
}

pub(crate) fn answered() -> Op {
    Op::Answered {
        local: "upstream-programs".into(),
        ask: 1,
        delivery: Delivery {
            to: 1,
            seq: 4,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn carried() -> Op {
    Op::Carried {
        local: "upstream-programs".into(),
        carried: Carried {
            request: 2,
            blob: code().blob,
            state: crosspond_contract::Carrying::Received,
        },
    }
}

pub(crate) fn one_mirror() -> Query {
    Query::Mirror {
        local: "upstream-programs".into(),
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
