//! What the rest of the network asks harness by a trait: whom of its agents to ask, who is at work and
//! what led to a post (`agents`), told from its own rows with the program of each place named as it is
//! called now; to hear of what happened at an address it subscribed to; to word the notices it
//! reports; and to say whether it has had enough of a reply.
use std::future::Future;

use ::program::implements::Called;
use ::program::{Awaiting, Ctx, Error, ExecCtx, QueryCtx};
use abi::open::Open;
use agents_trait::{
    Agents, AskableAgent, AskedIn, CallPart, Draft, DraftHeld, Gist, LiveFeed, Made, Mark, Origin,
    PostFate, PostHeard, ProviderWait, Standing, Stood, Stretch, Told, TurnNow, Where, Which, Whom,
    Whose, Work,
};
use asker_trait::Asker;
use identity_contract::AccountNumber;
use notifier_trait::{Change, Drawn, Notifier};
use pending_trait::Delivery;
use store::standings::On;
use store::{PageRequest, PageRows};
use subscriber_trait::{Announcement, Subscriber};

use crate::Op;
use crate::program::Harness;
use crate::sight::Sight;
use crate::{
    Asking, BoundConversation, Context, GistPart, GistTold, Place, PostDetails, WaitFor, WorkNow,
};
use crate::{
    askable, channels, gists, heard_live, place_names, post_facts, post_fates, provider_waits,
    public_activity, sessions,
};

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use agents_trait::Op as Asked;
    let Asked::Retry { conversation } = Called::opened::<Asked, Asked>(op)?;
    Some(crate::describe(&Op::Retry {
        thread: conversation,
    }))
}

impl Subscriber for Harness {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::posted::announced(ctx, activity)
    }
}

impl Notifier for Harness {
    fn words(_: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        crate::told_managers::words(change)
    }
}

impl Asker for Harness {
    fn enough(ctx: &QueryCtx, delivery: Delivery) -> Result<bool, Error> {
        crate::room_for_a_person::had_enough(ctx, &delivery)
    }

    fn interrupts(ctx: &QueryCtx, delivery: Delivery, has_worked: bool) -> Result<bool, Error> {
        crate::room_for_a_person::interrupts(ctx, &delivery, has_worked)
    }
}

impl Agents for Harness {
    fn retry(ctx: &Ctx, conversation: u64) -> impl Future<Output = Result<(), Error>> + 'static {
        let thread = conversation;
        <Harness as Awaiting>::execute(ctx.clone(), Op::Retry { thread })
    }

    fn askable(
        ctx: &QueryCtx,
        account: AccountNumber,
        of: Whom,
        page: PageRequest,
    ) -> Result<PageRows<AskableAgent>, Error> {
        let askable = match of {
            Whom::Anyone => askable::askable(ctx, account, &page),
            Whom::Named(starts) => askable::askable_named(ctx, account, &starts, &page),
            Whom::These(agents) => askable::askable_of(ctx, account, &agents),
        };
        askable.map(PageRows::from)
    }

    fn marks(ctx: &QueryCtx, of: Where, page: PageRequest) -> Result<PageRows<Open<Mark>>, Error> {
        let marks = match of {
            Where::At(at) => public_activity::marks(ctx, &place_names::address(ctx, at)?, &page)?,
            Where::PartsOf(resource) => {
                let resource = place_names::resource(ctx, resource)?;
                public_activity::marks_in_parts(ctx, &resource, &page)?
            }
        };
        let marks = marks.try_map(|mark| {
            Ok(Open::of(&Mark {
                conversation: mark.conversation,
                agent: mark.agent,
                at: place_names::now_at(ctx, &mark.place.threaded())?,
                state: mark.state,
            }))
        });
        marks.map(PageRows::from)
    }

    fn works(ctx: &QueryCtx, of: Whose, page: PageRequest) -> Result<PageRows<Open<Work>>, Error> {
        let sight = Sight::of(ctx);
        let works = match of {
            Whose::AtWork => sessions::at_work(ctx, &sight, &page)?,
            Whose::These(these) => sessions::work_of(ctx, &sight, these, &page)?,
            Whose::Agents(agent) => sessions::work_of_an_agent(ctx, &sight, agent, &page)?,
        };
        let items = works.items.iter().filter_map(Open::read);
        let items: Result<Vec<_>, Error> = items
            .map(|work| Ok(Open::of(&work_told(ctx, work)?)))
            .collect();
        Ok(PageRows {
            items: items?,
            next: works.next,
        })
    }

    fn standing(
        ctx: &QueryCtx,
        of: Which,
        page: PageRequest,
    ) -> Result<PageRows<Open<Standing>>, Error> {
        let bound = match of {
            Which::At(at) => channels::bound_here(ctx, at, &page)?,
            Which::These(these) => channels::standing_of(ctx, these, &page)?,
            Which::Link(link) => match linked(ctx, &link)? {
                Some(conversation) => channels::standing_of(ctx, vec![conversation], &page)?,
                None => channels::standing_at(ctx, vec![link], &page)?.map(|(_, bound)| bound),
            },
        };
        Ok(bound.map(|row| Open::of(&standing_told(row))).into())
    }

    fn turns(ctx: &QueryCtx, conversations: Vec<u64>) -> Result<Vec<Open<TurnNow>>, Error> {
        public_activity::turns_now(ctx, &Sight::of(ctx), &conversations)
    }

    fn unanswered(
        ctx: &QueryCtx,
        conversations: Vec<u64>,
    ) -> Result<Vec<Open<ProviderWait>>, Error> {
        provider_waits::waits(ctx, &conversations)
    }

    fn drafts(ctx: &QueryCtx, held: Vec<DraftHeld>) -> Result<Vec<Open<Draft>>, Error> {
        let drafts = public_activity::drafts(ctx, &Sight::of(ctx), held)?;
        let drafts = drafts.iter().filter_map(Open::read);
        drafts
            .map(|draft| {
                Ok(Open::of(&Draft {
                    conversation: draft.conversation,
                    at: place_names::now_at(ctx, &draft.place.threaded())?,
                    message: draft.message,
                    from: draft.from,
                    text: draft.text,
                    may_give_way: draft.may_give_way.0,
                }))
            })
            .collect()
    }

    fn feeds(ctx: &QueryCtx, conversations: Vec<u64>) -> Result<Vec<Open<LiveFeed>>, Error> {
        let feeds = heard_live::feeds(ctx, &Sight::of(ctx), conversations)?;
        let feeds = feeds.iter().filter_map(Open::read).map(LiveFeed::from);
        Ok(feeds.map(|feed| Open::of(&feed)).collect())
    }

    fn forming(ctx: &QueryCtx, conversation: u64) -> Result<Option<u64>, Error> {
        crate::replies::forming(ctx, conversation)
    }

    fn told(
        ctx: &QueryCtx,
        conversation: u64,
        from: u64,
        page: PageRequest,
    ) -> Result<PageRows<Open<Gist>>, Error> {
        let told = gists::from(ctx, &Sight::of(ctx), conversation, from, &page)?;
        Ok(told.filter_map(|gist| gist_told(&gist)).into())
    }

    fn told_between(
        ctx: &QueryCtx,
        stretches: Vec<Stretch>,
        page: PageRequest,
    ) -> Result<PageRows<(u32, Open<Gist>)>, Error> {
        let stretches = stretches
            .into_iter()
            .map(|stretch| harness_contract::Stretch {
                thread: stretch.conversation,
                since: stretch.since,
                to: stretch.to,
            });
        let stretches: Vec<_> = stretches.collect();
        let told = gists::between(ctx, &Sight::of(ctx), &stretches, &page)?;
        let items = told.items.iter();
        Ok(PageRows {
            items: items
                .filter_map(|(nth, gist)| Some((*nth, gist_told(gist)?)))
                .collect(),
            next: told.next,
        })
    }

    fn origins(
        ctx: &QueryCtx,
        messages: Vec<String>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Origin>>, Error> {
        let posts = post_facts::read(ctx, &Sight::of(ctx), messages, &page)?;
        let origins = posts.try_map(|post| Ok(Open::of(&origin_of(ctx, post)?)));
        origins.map(PageRows::from)
    }

    fn fates(ctx: &QueryCtx, posts: Vec<PostHeard>) -> Result<Vec<PostFate>, Error> {
        let fates = posts.into_iter().map(|post| {
            let heard = crate::PostHeard {
                message: post.message,
                feed: post.feed.map(crate::LiveFeed::from),
            };
            Ok(match post_fates::fate(ctx, &heard)? {
                crate::PostFate::Forms => PostFate::Forms,
                crate::PostFate::Posted => PostFate::Posted,
                crate::PostFate::Failed => PostFate::Failed,
                crate::PostFate::Withdrawn => PostFate::Withdrawn,
                crate::PostFate::BrokeOff => PostFate::BrokeOff,
            })
        });
        fates.collect()
    }
}

fn stood(ctx: &QueryCtx, place: &Place) -> Result<Stood, Error> {
    Ok(Stood {
        at: place_names::now_at(ctx, &place.threaded())?,
        is_a_room: place.is_a_room(),
    })
}

fn work_told(ctx: &QueryCtx, work: WorkNow) -> Result<Work, Error> {
    let place = work.place.as_ref();
    let asked = work.asked.map(|asked| {
        let place = Place::of(asked.at, asked.thread);
        Ok::<_, Error>(AskedIn {
            place: stood(ctx, &place)?,
            seq: asked.seq,
            by: asked.by,
        })
    });
    Ok(Work {
        conversation: work.conversation,
        agent: work.agent,
        at: place.map(|place| stood(ctx, place)).transpose()?,
        topic: work.topic,
        asked: asked.transpose()?,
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

fn standing_told(bound: BoundConversation) -> Standing {
    Standing {
        conversation: bound.conversation,
        agent: bound.agent,
        is_at_work: bound.asking != Asking::Idle,
        moved: harness_contract::moved_at(bound.last_time),
        waits_on: bound.waiting.map(waits_on),
        model: bound.kept.map(|kept| kept.model),
    }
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

fn gist_told(gist: &Open<harness_contract::Gist>) -> Option<Open<Gist>> {
    let gist = gist.read()?;
    let told = gist.told.iter().filter_map(Open::read);
    let told = told.filter_map(|told| match told {
        GistTold::Asked(_) => Some(Told::Asked),
        GistTold::Called { part, doing, kind } => Some(Told::Called {
            part: part_of(part),
            doing,
            kind,
        }),
        GistTold::Posted { part, message, .. } => Some(Told::Posted {
            part: part_of(part),
            message,
        }),
        GistTold::Ended { text } => text.map(|_| Told::Spoke),
        GistTold::CameBack { call, links } => Some(Told::CameBack { call, links }),
        GistTold::Refused { call, parts } => Some(Told::Refused { call, parts }),
    });
    Some(Open::of(&Gist {
        seq: gist.seq,
        time: gist.time,
        told: told.map(|told| Open::of(&told)).collect(),
    }))
}

fn part_of(part: GistPart) -> CallPart {
    CallPart {
        call: part.call,
        nth: part.nth,
    }
}

fn origin_of(ctx: &QueryCtx, post: PostDetails) -> Result<Origin, Error> {
    let PostDetails { facts, thinking } = post;
    let at = facts.bound.map(|place| stood(ctx, &place)).transpose()?;
    let made = facts.turn.map(|turn| {
        let filled = match (turn.context, turn.window) {
            (Context::Measured(tokens), Some(window)) => {
                tokens.saturating_mul(100).checked_div(window)
            }
            _ => None,
        };
        let usage = turn.usage;
        Made {
            model: turn.model,
            effort: thinking.map(|level| level.word().to_owned()),
            read: (usage.input)
                .saturating_add(usage.cache_read)
                .saturating_add(usage.cache_write),
            cached: usage.cache_read,
            wrote: usage.output,
            filled,
        }
    });
    Ok(Origin {
        message: facts.message,
        conversation: facts.conversation,
        at,
        is_inbox: facts.current,
        topic: facts.topic,
        made,
    })
}
