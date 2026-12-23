//! A working value of each wake op and query an account sends, as `#[tool_op]` and `#[tool_query]`
//! name them: what an agent edits rather than build one from the schema.
use crate::{Op, PageRequest, Query, Seen, WaitFor};

pub(crate) fn wake_on() -> Op {
    Op::WakeOn {
        event: WaitFor::Ref {
            repo: "programs".into(),
            reference: "refs/heads/dev".into(),
        },
    }
}

pub(crate) fn wake_listener() -> Op {
    Op::WakeListener {
        listener: 3,
        event: WaitFor::Change {
            repo: "programs".into(),
            n: 12,
        },
    }
}

pub(crate) fn wake_since() -> Op {
    Op::WakeSince {
        listener: None,
        event: WaitFor::Ref {
            repo: "programs".into(),
            reference: "refs/heads/dev".into(),
        },
        seen: Seen::Ref {
            commit: Some("ab".repeat(20)),
        },
    }
}

pub(crate) fn wake_marked() -> Op {
    Op::WakeMarked {
        listener: Some(3),
        mark: Some(b"the release".to_vec()),
        event: WaitFor::Height { height: 500 },
        seen: None,
    }
}

pub(crate) fn marked() -> Query {
    Query::Marked { id: 7 }
}

pub(crate) fn cancel() -> Op {
    Op::Cancel { id: 7 }
}

pub(crate) fn pod_wait() -> Op {
    Op::PodWait { id: 7 }
}

pub(crate) fn subscribe() -> Op {
    Op::Subscribe { limit: 100 }
}

pub(crate) fn one() -> Query {
    Query::Wake { id: 7 }
}

pub(crate) fn wakes() -> Query {
    Query::Wakes {
        account: 21,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn alarm() -> Query {
    Query::Alarm { id: 7 }
}

pub(crate) fn alarms() -> Query {
    Query::Alarms {
        account: 21,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn overdue() -> Query {
    Query::Overdue {
        blocks: 60,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}
