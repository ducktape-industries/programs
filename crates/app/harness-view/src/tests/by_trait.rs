//! What the fake harness answers by `agents`, the trait it implements: its own answers in that trait's
//! rows.
use ::store::PageRows;
use ::store::standings::On;
use abi::open::Open;
use agents_trait::{AskedIn, Query, Reply, Standing, Stood, Which, Work};
use harness::{BoundConversation, WaitFor, WorkNow};

use super::*;

type Answered<T> = Option<Result<T, Error>>;

pub(super) fn answers(
    asked: Query,
    harness: impl Fn(harness::Query) -> Answered<harness::Reply>,
) -> Answered<Reply> {
    use harness::Query as Its;
    let asked = match asked {
        Query::Works {
            of: agents_trait::Whose::AtWork,
            page,
        } => Its::AtWork { page },
        Query::Standing {
            of: Which::Link(link),
            page,
        } => {
            let links = vec![link];
            Its::StandingAt { links, page }
        }
        Query::Turns { conversations } => Its::TurnsNow { conversations },
        Query::Unanswered { conversations } => Its::WaitsOnProvider { conversations },
        Query::Feeds { conversations } => Its::LiveFeeds { conversations },
        Query::Forming { conversation } => Its::ReplyForming {
            thread: conversation,
        },
        other => panic!("unexpected question of the agents: {other:?}"),
    };
    Some(harness(asked)?.map(in_its_rows))
}

fn in_its_rows(reply: harness::Reply) -> Reply {
    match reply {
        harness::Reply::AtWork(rows) => {
            let works = rows.items.iter().filter_map(Open::read);
            Reply::Works(PageRows {
                items: works.map(|row| Open::of(&work(row))).collect(),
                next: rows.next,
            })
        }
        harness::Reply::StandingAt(page) => {
            let there = (page.items.into_iter()).map(|(_, row)| Open::of(&standing(row)));
            Reply::Standing(PageRows {
                items: there.collect(),
                next: page.next,
            })
        }
        harness::Reply::TurnsNow(turns) => Reply::Turns(turns),
        harness::Reply::WaitsOnProvider(waits) => Reply::Unanswered(waits),
        harness::Reply::LiveFeeds(feeds) => {
            let feeds = feeds.iter().filter_map(Open::read);
            let feeds = feeds.map(agents_trait::LiveFeed::from);
            Reply::Feeds(feeds.map(|feed| Open::of(&feed)).collect())
        }
        harness::Reply::ReplyForming(forming) => Reply::Forming(forming),
        other => panic!("no answer the trait has: {other:?}"),
    }
}

fn stood(place: &harness::Place) -> Stood {
    Stood {
        at: place.threaded(),
        is_a_room: place.is_a_room(),
    }
}

fn work(row: WorkNow) -> Work {
    Work {
        conversation: row.conversation,
        agent: row.agent,
        at: row.place.as_ref().map(stood),
        topic: row.topic,
        asked: row.asked.map(|asked| AskedIn {
            place: stood(&harness::Place::of(asked.at, asked.thread)),
            seq: asked.seq,
            by: asked.by,
        }),
    }
}

fn standing(row: BoundConversation) -> Standing {
    Standing {
        conversation: row.conversation,
        agent: row.agent,
        is_at_work: row.asking != Asking::Idle,
        moved: Some(row.last_time),
        waits_on: row.waiting.map(|wait| match wait {
            WaitFor::Work {
                about: Some(link), ..
            } => On::Link(link),
            WaitFor::Work { program, .. } => On::Words(program),
            other => panic!("harness says no such wait: {other:?}"),
        }),
        model: None,
    }
}
