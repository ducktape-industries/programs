//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an
//! agent edits rather than build one from the schema.
use store::PageRequest;
use store::ends::LinkEnds;
use store::labels::LinkPreviews;
use store::standings::LinkStandings;

use crate::{FeedId, Form, Got, Op, Over, Parts, Query, Reached, Recipe, Thing, When, known};

const FEED: FeedId = 3;
const OPEN_DAY: u64 = 1_799_298_000_000;

fn page() -> PageRequest {
    PageRequest::first(20)
}

fn paths() -> Vec<Vec<String>> {
    vec![vec!["3".into()], vec!["3".into(), "14".into()]]
}

fn open_day() -> Thing {
    Thing {
        id: "event_317870357@meetup.com".into(),
        title: "Learn and hack night".into(),
        words: "Bring a laptop and something you are building.".into(),
        at: Some(When::at(OPEN_DAY)),
        link: "https://www.meetup.com/rust-london-user-group/events/317870357/".into(),
        ..Thing::default()
    }
}

pub(crate) fn try_an_address() -> Op {
    Op::Try {
        address: "https://www.meetup.com/rust-london-user-group/".into(),
        recipe: None,
    }
}

pub(crate) fn confirm() -> Op {
    Op::Confirm {
        feed: FEED,
        name: "Rust London events".into(),
        parts: known::calendar().parts,
        every: 15,
    }
}

pub(crate) fn change() -> Op {
    Op::Change {
        feed: FEED,
        name: None,
        every: Some(60),
    }
}

pub(crate) fn again() -> Op {
    Op::Again {
        feed: FEED,
        address: Some("https://www.meetup.com/rust-london/".into()),
        recipe: None,
    }
}

pub(crate) fn look() -> Op {
    Op::Look { feed: FEED }
}

pub(crate) fn unfollow() -> Op {
    Op::Unfollow { feed: FEED }
}

pub(crate) fn teach() -> Op {
    Op::Teach {
        recipe: Box::new(Recipe {
            name: "Discourse topics".into(),
            addresses: vec!["https://meta.discourse.org/latest".into()],
            read: "https://meta.discourse.org/latest.json?order=created".into(),
            headers: Vec::new(),
            form: Form::Json {
                items: "topic_list.topics".into(),
            },
            parts: Parts {
                id: "id".into(),
                title: "title".into(),
                words: "excerpt".into(),
                who: "last_poster_username".into(),
                at: String::new(),
                created: "created_at".into(),
                changed: "bumped_at".into(),
                state: String::new(),
                link: "https://meta.discourse.org/t/{id}".into(),
            },
            over: Some(Over {
                at: "closed".into(),
                says: vec!["true".into()],
            }),
            skip: None,
            since: None,
            next: None,
        }),
    }
}

pub(crate) fn forget() -> Op {
    Op::Forget {
        name: "Discourse topics".into(),
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        name: "Workshop bookings".into(),
    }
}

pub(crate) fn bring() -> Op {
    Op::Bring {
        feed: FEED,
        things: vec![open_day()],
    }
}

pub(crate) fn read() -> Op {
    Op::Read {
        feed: FEED,
        look: 7,
        got: Got::Things {
            things: vec![open_day()],
            end: Some(Reached::default()),
        },
    }
}

pub(crate) fn due() -> Op {
    Op::Due { feed: FEED }
}

pub(crate) fn tell() -> Op {
    Op::Tell { feed: FEED }
}

pub(crate) fn sweep() -> Op {
    Op::Sweep { feed: FEED }
}

pub(crate) fn lost() -> Op {
    Op::Lost {
        node: vec![7; 32],
        limit: 100,
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear
}

pub(crate) fn feeds() -> Query {
    Query::Feeds { page: page() }
}

pub(crate) fn feed() -> Query {
    Query::Feed { feed: FEED }
}

pub(crate) fn sample() -> Query {
    Query::Sample { feed: FEED }
}

pub(crate) fn things() -> Query {
    Query::Things {
        feed: FEED,
        page: page(),
    }
}

pub(crate) fn moved() -> Query {
    Query::Moved {
        feed: FEED,
        since: 120,
        page: page(),
    }
}

pub(crate) fn ahead() -> Query {
    Query::Ahead {
        feed: FEED,
        from: OPEN_DAY,
        page: page(),
    }
}

pub(crate) fn thing() -> Query {
    Query::Thing { feed: FEED, n: 14 }
}

pub(crate) fn known() -> Query {
    Query::Known {
        feed: FEED,
        ids: vec!["event_317870357@meetup.com".into()],
    }
}

pub(crate) fn recipes() -> Query {
    Query::Recipes { page: page() }
}

pub(crate) fn fits() -> Query {
    Query::Fits {
        address: "https://github.com/outline/outline/issues".into(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: paths(),
        page: page(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(LinkStandings {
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

pub(crate) fn common() -> Query {
    Query::Common
}
