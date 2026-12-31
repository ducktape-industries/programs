//! What the fake harness answers by `agents`, the trait it implements: its own answers in that trait's
//! rows.
use std::collections::BTreeMap;

use ::store::PageRows;
use ::store::standings::On;
use abi::open::Open;
use agents_trait::{
    ActivityState, AskedIn, Followed, LiveFeed, Now, Query, Reply, Stood, Turn, Which, Work,
};
use harness::{BoundConversation, PageRequest, Query as Its, TurnNow, WaitFor, WorkNow};

use super::*;

type Answered<T> = Option<Result<T, Error>>;

pub(super) fn answers(
    asked: Query,
    harness: impl Fn(harness::Query) -> Answered<harness::Reply>,
) -> Answered<Reply> {
    let asked = match asked {
        Query::At {
            which: Which::AtWork,
            page,
        } => Its::AtWork { page },
        Query::At {
            which: Which::Link(link),
            page,
        } => {
            let links = vec![link];
            Its::StandingAt { links, page }
        }
        Query::At {
            which: Which::These(conversations),
            page,
        } => Its::StandingOf {
            conversations,
            page,
        },
        Query::Now { of } => return now(&of, harness),
        other => panic!("unexpected question of the agents: {other:?}"),
    };
    Some(harness(asked)?.map(in_its_rows))
}

fn in_its_rows(reply: harness::Reply) -> Reply {
    match reply {
        harness::Reply::AtWork(rows) => {
            let works = rows.items.iter().filter_map(Open::read);
            Reply::At(PageRows {
                items: works.map(|row| Open::of(&work(row))).collect(),
                next: rows.next,
            })
        }
        harness::Reply::BoundHere(page) => {
            let items = page
                .items
                .into_iter()
                .map(|row| Open::of(&standing(row)))
                .collect();
            Reply::At(PageRows {
                items,
                next: page.next,
            })
        }
        harness::Reply::StandingAt(page) => {
            let there = (page.items.into_iter()).map(|(_, row)| Open::of(&standing(row)));
            Reply::At(PageRows {
                items: there.collect(),
                next: page.next,
            })
        }
        other => panic!("no answer the trait has: {other:?}"),
    }
}

fn now(
    of: &[Followed],
    harness: impl Fn(harness::Query) -> Answered<harness::Reply>,
) -> Answered<Reply> {
    let asked: Vec<u64> = of.iter().map(|one| one.conversation).collect();
    let heard = of.iter().filter(|one| one.hears);
    let heard = heard.map(|one| one.conversation).collect();
    let mut told: BTreeMap<u64, Now> = BTreeMap::new();
    for asked in [
        Its::StandingOf {
            conversations: asked.clone(),
            page: PageRequest::every(),
        },
        Its::TurnsNow {
            conversations: asked.clone(),
        },
        Its::WaitsOnProvider {
            conversations: asked,
        },
        Its::LiveFeeds {
            conversations: heard,
        },
    ] {
        match harness(asked)? {
            Ok(reply) => tell(&mut told, reply),
            Err(refused) => return Some(Err(refused)),
        }
    }
    Some(Ok(Reply::Now(told.values().map(Open::of).collect())))
}

fn tell(told: &mut BTreeMap<u64, Now>, reply: harness::Reply) {
    match reply {
        harness::Reply::BoundHere(open) => {
            for row in open.items {
                let is_at_work = row.asking != Asking::Idle;
                let now = Now {
                    does: is_at_work.then_some(ActivityState::Preparing),
                    moved: Some(row.last_time),
                    ..Now::of(row.conversation, ActivityState::Preparing)
                };
                told.insert(row.conversation, now);
            }
        }
        harness::Reply::TurnsNow(turns) => {
            for turn in turns.iter().filter_map(Open::<TurnNow>::read) {
                if let Some(now) = told.get_mut(&turn.conversation) {
                    now.turn = Some(Turn::from(turn));
                }
            }
        }
        harness::Reply::WaitsOnProvider(waits) => {
            for wait in waits.iter().filter_map(Open::read) {
                if let Some(now) = told.get_mut(&wait.conversation) {
                    now.unanswered = Some(wait.provider);
                }
            }
        }
        harness::Reply::LiveFeeds(feeds) => {
            for feed in feeds.iter().filter_map(Open::read) {
                if let Some(now) = told.get_mut(&feed.conversation) {
                    now.feed = Some(LiveFeed::from(feed));
                }
            }
        }
        other => panic!("not what a conversation does now: {other:?}"),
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
        held_for: row.place.as_ref().map(stood),
        topic: row.topic,
        asked: row.asked.map(|asked| AskedIn {
            place: stood(&harness::Place::of(asked.at, asked.thread)),
            seq: asked.seq,
            by: asked.by,
        }),
        ..Work::of(row.agent, row.conversation)
    }
}

fn standing(row: BoundConversation) -> Work {
    let is_at_work = row.asking != Asking::Idle;
    Work {
        is_at_work,
        rests_since: (!is_at_work).then_some(row.last_time),
        waits_on: row.waiting.map(|wait| match wait {
            WaitFor::Work {
                about: Some(link), ..
            } => On::Link(link),
            WaitFor::Work { program, .. } => {
                On::Words(program.rsplit('/').next().unwrap().to_owned())
            }
            other => panic!("harness says no such wait: {other:?}"),
        }),
        ..Work::of(row.agent, row.conversation)
    }
}
