//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use scheduler_contract::RunRefused;
use store::PageRequest;
use store::ends::LinkEnds;
use store::labels::LinkPreviews;

use crate::{Op, Query};

const RELEASES: &str = "library-releases";
const WASMTIME: &str = "library-releases/wasmtime";

fn name() -> String {
    WASMTIME.into()
}

fn page() -> PageRequest {
    PageRequest::first(20)
}

fn paths() -> Vec<Vec<String>> {
    let feed = vec![RELEASES.to_owned(), "wasmtime".to_owned()];
    let entry = [feed.clone(), vec!["14".to_owned()]].concat();
    vec![feed, entry]
}

pub(crate) fn follow() -> Op {
    Op::Follow {
        name: name(),
        url: "https://github.com/bytecodealliance/wasmtime/releases.atom".into(),
        every: 240,
        how: None,
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        name: "shop/issues".into(),
        url: "https://github.com/acme/shop/issues".into(),
        every: 60,
        how: None,
    }
}

pub(crate) fn hand_in() -> Op {
    let issue = r#"{"number": 7, "title": "The till prints twice", "state": "open", "user": {"login": "mina"}, "body": "", "html_url": "https://github.com/acme/shop/issues/7", "created_at": "2027-01-05T09:00:00Z"}"#;
    Op::HandIn {
        name: "shop/issues".into(),
        page: format!("[{issue}]"),
    }
}

pub(crate) fn change() -> Op {
    Op::Change {
        name: name(),
        url: None,
        every: Some(60),
        how: None,
    }
}

pub(crate) fn unfollow() -> Op {
    Op::Unfollow { name: name() }
}

pub(crate) fn due() -> Op {
    Op::Due {
        feed: 3,
        booked: 41,
    }
}

pub(crate) fn not_due() -> Op {
    Op::NotDue {
        feed: 3,
        booked: 41,
        refused: RunRefused {
            entry: 4120,
            refusal: abi::Refusal::new("out_of_fuel", "the run spent all it had"),
        },
    }
}

pub(crate) fn look() -> Op {
    Op::Look { feed: 3, look: 41 }
}

pub(crate) fn carry_on() -> Op {
    Op::CarryOn
}

pub(crate) fn feeds() -> Query {
    Query::Feeds {
        under: Some(RELEASES.into()),
        page: page(),
    }
}

pub(crate) fn behind() -> Query {
    Query::Behind { page: page() }
}

pub(crate) fn feed() -> Query {
    Query::Feed { name: name() }
}

pub(crate) fn entries() -> Query {
    Query::Entries {
        name: name(),
        page: page(),
    }
}

pub(crate) fn since() -> Query {
    Query::Since {
        name: name(),
        n: 13,
        page: page(),
    }
}

pub(crate) fn entry() -> Query {
    Query::Entry {
        name: name(),
        n: 14,
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(LinkEnds {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn confirm() -> Op {
    Op::Confirm { name: name() }
}

pub(crate) fn latest() -> Query {
    Query::Latest {
        name: name(),
        page: page(),
    }
}

pub(crate) fn ahead() -> Query {
    Query::Ahead {
        name: name(),
        page: page(),
    }
}
