//! What the `agents` trait tells of a conversation (`agents_trait`): who works where and on what, told
//! from what no step of a turn moves, so that whoever keeps that standing is told nothing by a step;
//! and what each does now, told whole of one block to whoever follows it.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx, corrupt};
use abi::open::{Later, Open};
use agents_trait::{
    AskedIn, Followed, LiveFeed, Made, Now, PostFate, PostHeld, Stood, Turn, Which, Work, Wrote,
};
use harness_contract::moved_at;
use messaging_trait::Address;
use store::standings::On;
use store::{PageRequest, PageResponse, PageRows};

use crate::conversations::{binding_of, is_current};
use crate::sight::Sight;
use crate::state::{ASKED_IN, THREADS};
use crate::threads::{Lasting, lasting};
use crate::{
    Context, Draft, DraftHeld, Mark, Place, PostTurn, SessionStatus, TurnNow, WaitFor, channels,
    heard_live, place_names, post_facts, post_fates, provider_waits, public_activity, sessions,
    under_way,
};

pub(crate) fn at(
    ctx: &QueryCtx,
    which: Which,
    page: &PageRequest,
) -> Result<PageRows<Open<Work>>, Error> {
    let works = Works {
        ctx,
        sight: Sight::of(ctx),
    };
    let told = match which {
        Which::AtWork => {
            sessions::numbers_at_work(ctx, page)?.try_map(|id| works.at_work(&kept(ctx, id)?))?
        }
        Which::At(at) => {
            let at = place_names::address(ctx, at)?;
            public_activity::marks(ctx, &at, page)?.try_map(|mark| works.marked(mark))?
        }
        Which::PartsOf(resource) => {
            let resource = place_names::resource(ctx, resource)?;
            let marks = public_activity::marks_in_parts(ctx, &resource, page)?;
            marks.try_map(|mark| works.marked(mark))?
        }
        Which::Link(link) => {
            let open = match linked(ctx, &link)? {
                Some(conversation) => open_of(ctx, vec![conversation], page)?,
                None => channels::open_at_link(ctx, &link, page)?,
            };
            open.try_map(|id| works.of(&kept(ctx, id)?))?
        }
        Which::These(these) => {
            open_of(ctx, these, page)?.try_map(|id| works.of(&kept(ctx, id)?))?
        }
        Which::Of(agent) => sessions::numbers(ctx, agent, SessionStatus::Live, page)?
            .try_map(|id| works.of(&kept(ctx, id)?))?,
        Which::Wrote(messages) => works.that_wrote(messages, page)?,
    };
    Ok(told.map(|work| Open::of(&work)).into())
}

enum Rest {
    On(On),
    Until(u64),
}

struct Works<'a> {
    ctx: &'a QueryCtx,
    sight: Sight<'a>,
}

impl Works<'_> {
    fn at_work(&self, one: &Lasting) -> Result<Work, Error> {
        let ctx = self.ctx;
        let held_for = binding_of(ctx, one)?;
        let asked = ASKED_IN.get(ctx, &one.id)?.map(|asked| {
            Ok::<_, Error>(AskedIn {
                place: stood(ctx, &Place::of(asked.at, asked.thread))?,
                seq: asked.seq,
                by: asked.by,
            })
        });
        Ok(Work {
            held_for: held_for.map(|place| stood(ctx, &place)).transpose()?,
            is_inbox: is_current(ctx, one)?,
            topic: self.sight.topic(one.id)?,
            asked: asked.transpose()?,
            model: crate::kept::next(ctx, one.id)?.map(|kept| kept.model),
            ..Work::of(one.agent, one.id)
        })
    }

    fn of(&self, one: &Lasting) -> Result<Work, Error> {
        let work = self.at_work(one)?;
        let row = THREADS
            .get(self.ctx, &one.id)?
            .ok_or_else(|| gone(one.id))?;
        if sessions::is_at_work(self.ctx, &row)? {
            return Ok(work);
        }
        let (waits_on, booked_for) = match self.rests_until(&row)? {
            Some(Rest::On(on)) => (Some(on), None),
            Some(Rest::Until(time)) => (Some(On::Words(booked_time(time))), Some(time)),
            None => (None, None),
        };
        Ok(Work {
            is_at_work: false,
            rests_since: moved_at(row.last_time),
            waits_on,
            booked_for: Later(booked_for),
            ..work
        })
    }

    fn rests_until(&self, row: &crate::ThreadRow) -> Result<Option<Rest>, Error> {
        let ctx = self.ctx;
        if row.closed {
            return Ok(None);
        }
        if let Some(work) = under_way::waited(ctx, row.id)? {
            return Ok(Some(Rest::On(waits_on(work))));
        }
        if crate::external::is_external(ctx, row.id) {
            return Ok(None);
        }
        if let Some(crate::Wake::Handed { taker, .. }) =
            crate::wakes::handed(ctx, row)?.next().transpose()?
        {
            return Ok(Some(Rest::On(On::Account(taker))));
        }
        let mut time = None;
        let mut height = None;
        for wake in crate::wakes::booked(ctx, row)? {
            let crate::Wake::Booking { entry } = wake? else {
                continue;
            };
            match crate::bookings::booked_for(ctx, entry)? {
                Some(at) => time = Some(at.min(time.unwrap_or(at))),
                None => {
                    let at = crate::bookings::booked(ctx, entry)?.height;
                    height = Some(at.min(height.unwrap_or(at)));
                }
            }
        }
        Ok(time
            .map(Rest::Until)
            .or_else(|| height.map(|at| Rest::On(On::Words(format!("#{at}"))))))
    }

    fn marked(&self, mark: Mark) -> Result<Work, Error> {
        let work = self.of(&kept(self.ctx, mark.conversation)?)?;
        Ok(Work {
            at: Some(place_names::now_at(self.ctx, &mark.place.threaded())?),
            is_held: mark.state == crate::ActivityState::Held,
            ..work
        })
    }

    fn that_wrote(
        &self,
        messages: Vec<String>,
        page: &PageRequest,
    ) -> Result<PageResponse<Work>, Error> {
        let posts = post_facts::read(self.ctx, &self.sight, messages, page)?;
        let mut works: Vec<Work> = Vec::new();
        for post in posts.items {
            let conversation = post.facts.conversation;
            let nth = works
                .iter()
                .position(|work| work.conversation == conversation);
            let nth = match nth {
                Some(nth) => nth,
                None => {
                    works.push(self.of(&kept(self.ctx, conversation)?)?);
                    works.len() - 1
                }
            };
            let thinking = post.thinking.map(|level| level.word().to_owned());
            works[nth].wrote.push(Wrote {
                message: post.facts.message,
                made: post.facts.turn.map(|turn| made(turn, thinking)),
            });
        }
        Ok(PageResponse {
            height: posts.height,
            items: works,
            next: posts.next,
        })
    }
}

fn kept(ctx: &QueryCtx, conversation: u64) -> Result<Lasting, Error> {
    lasting(ctx, conversation)?.ok_or_else(|| gone(conversation))
}

fn gone(conversation: u64) -> Error {
    corrupt(
        "work",
        &conversation.to_be_bytes(),
        "a conversation named as an agent's is gone",
    )
}

fn open_of(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let asked = listing.slice(&conversations)?;
    let mut open = Vec::new();
    for conversation in asked.items {
        if lasting(ctx, conversation)?.is_some_and(|one| !one.closed) {
            open.push(conversation);
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items: open,
        next: asked.next,
    })
}

/// The conversation a link names by its number, where it is one of harness's.
fn linked(ctx: &QueryCtx, link: &str) -> Result<Option<u64>, Error> {
    let Ok(link) = ducklink::Link::parse(link) else {
        return Ok(None);
    };
    let Some((_, conversation)) = agents_trait::link::of(&link.tail) else {
        return Ok(None);
    };
    let is_ours = link.chain.authority() == crate::agents::network(ctx)?
        && ctx.runs_as(&link.program)? == ctx.env().program;
    Ok(is_ours.then_some(conversation))
}

fn stood(ctx: &QueryCtx, place: &Place) -> Result<Stood, Error> {
    Ok(Stood {
        at: place_names::now_at(ctx, &place.threaded())?,
        is_a_room: place.is_a_room(),
    })
}

fn booked_time(time: u64) -> String {
    let utc = crate::clock::utc(time);
    let date = utc
        .strip_suffix(":00Z")
        .unwrap_or_else(|| utc.trim_end_matches('Z'))
        .replace('T', " ");
    format!("{date} UTC")
}

fn waits_on(wait: WaitFor) -> On {
    match wait {
        WaitFor::Work {
            about: Some(link), ..
        } => On::Link(link),
        WaitFor::Work { program, .. } => {
            let name = program.rsplit('/').next().unwrap_or(&program);
            On::Words(name.to_owned())
        }
        other => On::Words(crate::waits::words(&other)),
    }
}

fn made(turn: PostTurn, effort: Option<String>) -> Made {
    let filled = match (turn.context, turn.window) {
        (Context::Measured(tokens), Some(window)) => tokens.saturating_mul(100).checked_div(window),
        _ => None,
    };
    let usage = turn.usage;
    Made {
        model: turn.model,
        effort,
        read: (usage.input)
            .saturating_add(usage.cache_read)
            .saturating_add(usage.cache_write),
        cached: usage.cache_read,
        wrote: usage.output,
        filled,
    }
}

pub(crate) fn now(ctx: &QueryCtx, of: Vec<Followed>) -> Result<Vec<Open<Now>>, Error> {
    let sight = Sight::of(ctx);
    let asked: Vec<u64> = of.iter().map(|one| one.conversation).collect();
    let turns = public_activity::turns_now(ctx, &sight, &asked)?;
    let turns = turns.iter().filter_map(Open::read);
    let mut turns: BTreeMap<u64, TurnNow> = turns.map(|turn| (turn.conversation, turn)).collect();
    let waits = provider_waits::waits(ctx, &asked)?;
    let waits = waits.iter().filter_map(Open::read);
    let mut waits: BTreeMap<u64, String> = waits
        .map(|wait| (wait.conversation, wait.provider))
        .collect();
    let heard = of.iter().filter(|one| one.hears);
    let heard = heard.map(|one| one.conversation).collect();
    let feeds = heard_live::feeds(ctx, &sight, heard)?;
    let feeds = feeds.iter().filter_map(Open::read);
    let mut feeds: BTreeMap<u64, LiveFeed> = feeds
        .map(|feed| (feed.conversation, LiveFeed::from(feed)))
        .collect();
    let mut told = Vec::new();
    for Followed {
        conversation,
        shows,
        ..
    } in of
    {
        let Some(row) = THREADS.get(ctx, &conversation)? else {
            continue;
        };
        let state = public_activity::activity_state(ctx, &row)?;
        let is_over = row.closed || state == crate::ActivityState::Waiting;
        let rests = is_over && !sessions::is_at_work(ctx, &row)?;
        let shown = match shows {
            Some(posts) => Shown::of(ctx, &sight, conversation, posts)?,
            None => Shown::default(),
        };
        told.push(Open::of(&Now {
            conversation,
            does: (!rests).then_some(state),
            moved: moved_at(row.last_time),
            turn: turns.remove(&conversation).map(Turn::from),
            unanswered: waits.remove(&conversation),
            writes_at: writes_at(ctx, &sight, &row)?,
            feed: feeds.remove(&conversation),
            draft: shown.draft,
            fates: shown.fates,
        }));
    }
    Ok(told)
}

fn writes_at(
    ctx: &QueryCtx,
    sight: &Sight,
    row: &crate::ThreadRow,
) -> Result<Option<Address>, Error> {
    let Some((place, _)) = public_activity::post_place(ctx, row)? else {
        return Ok(None);
    };
    let sees = (sight.of_conversation(row.id)).sees(&place.address().resource);
    let at = sees.then(|| place_names::now_at(ctx, &place.threaded()));
    at.transpose()
}

/// What is told only of a conversation whose words are shown.
#[derive(Default)]
struct Shown {
    draft: Option<agents_trait::Draft>,
    fates: Vec<PostFate>,
}

impl Shown {
    fn of(
        ctx: &QueryCtx,
        sight: &Sight,
        conversation: u64,
        posts: Vec<PostHeld>,
    ) -> Result<Shown, Error> {
        let drafts = public_activity::drafts(ctx, sight, held(conversation, &posts))?;
        let draft = drafts.iter().find_map(Open::read);
        let fates = posts.into_iter().map(|post| {
            let heard = crate::PostHeard {
                message: post.message,
                feed: post.heard.map(crate::LiveFeed::from),
            };
            Ok(match post_fates::fate(ctx, &heard)? {
                crate::PostFate::Forms => PostFate::Forms,
                crate::PostFate::Posted => PostFate::Posted,
                crate::PostFate::Failed => PostFate::Failed,
                crate::PostFate::Withdrawn => PostFate::Withdrawn,
                crate::PostFate::BrokeOff => PostFate::BrokeOff,
            })
        });
        let fates: Result<Vec<PostFate>, Error> = fates.collect();
        Ok(Shown {
            draft: draft.map(|draft| draft_told(ctx, draft)).transpose()?,
            fates: fates?,
        })
    }
}

/// The posts of a conversation a reader holds, as drafts are asked for. The first says only which
/// conversation, for a reader who holds none.
fn held(conversation: u64, posts: &[PostHeld]) -> Vec<DraftHeld> {
    let asked = DraftHeld {
        conversation,
        message: None,
        bytes: 0,
    };
    let held = posts.iter().map(|post| DraftHeld {
        conversation,
        message: Some(post.message.clone()),
        bytes: post.bytes,
    });
    [asked].into_iter().chain(held).collect()
}

fn draft_told(ctx: &QueryCtx, draft: Draft) -> Result<agents_trait::Draft, Error> {
    Ok(agents_trait::Draft {
        at: place_names::now_at(ctx, &draft.place.threaded())?,
        message: draft.message,
        from: draft.from,
        text: draft.text,
        may_give_way: draft.may_give_way.0,
    })
}
