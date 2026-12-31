//! What the rest of the network asks harness by a trait: whom of its agents to ask, who works where
//! and on what, and what each does and did (`agents`), told from its own rows with the program of each
//! place named as it is called now; to hear of what happened at an address it subscribed to; to word
//! the notices it reports; to say whether it has had enough of a reply; and to say whose conversations
//! a row of its own that has an owner stands for. Nothing of its own is talked about there. What it is
//! sent by a trait is what a person does in their own encrypted conversation with an agent, whom a screen
//! of another program shows them.
use std::future::Future;

use ::program::{Awaiting, Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use abi::open::Open;
use agents_trait::{
    Agents, AskableAgent, CallPart, Followed, Gist, Now, Stretch, Told, Which, Whom, Work,
};
use asker_trait::Asker;
use identity_role::{AccountNumber, known};
use notifier_trait::{Change, Drawn, Notifier};
use pending_trait::Delivery;
use resource_trait::{Access, Address, Described, Label, Resource, Resources, What};
use sealed_talk_trait::{SealedTalk, SealedTalks};
use store::{PageRequest, PageRows};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Harness;
use crate::sight::Sight;
use crate::state::CONVERSATIONS;
use crate::{GistPart, GistTold, Op, askable, gists, works};

const AGENT: &str = "agent";

impl Subscriber for Harness {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::posted::announced(ctx, activity)
    }
}

impl Notifier for Harness {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        match crate::talks::words(ctx, change)? {
            Some(words) => Ok(Some(words)),
            None => crate::told_managers::words(change),
        }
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

impl Resources for Harness {
    fn access(_: &QueryCtx, _: &str, _: &str) -> Result<Option<Access>, Error> {
        Ok(None)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let What::Item { key } = what else {
            return Ok(None);
        };
        let Ok(agent) = CONVERSATIONS.key_of(&key) else {
            return Ok(None);
        };
        let id = agent.to_string();
        Ok(known(ctx, agent)?.map(|agent| Described {
            at: Address::of(Resource::new(&ctx.env().program, AGENT, &id)),
            seq: None,
            label: Some(Label {
                title: agent.called(),
                path: vec![id],
            }),
        }))
    }
}

impl SealedTalks for Harness {
    fn ask_again(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let thread = crate::talks::of_its_person(&ctx, resource)?.ok_or_else(|| {
                wrong_state("its agent heard nothing in that conversation yet that it could answer")
            })?;
            <Harness as Awaiting>::execute(ctx, Op::Retry { thread }).await
        }
    }

    fn clear_notes(
        ctx: &Ctx,
        resource: Resource,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        <Harness as Awaiting>::execute(ctx.clone(), Op::ClearNotes { resource })
    }

    fn sealed_talk(
        ctx: &QueryCtx,
        agent: AccountNumber,
        resource: Option<Resource>,
    ) -> Result<Option<SealedTalk>, Error> {
        crate::talks::read(ctx, &Sight::of(ctx), agent, resource)
    }
}

impl Agents for Harness {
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

    fn at(ctx: &QueryCtx, which: Which, page: PageRequest) -> Result<PageRows<Open<Work>>, Error> {
        works::at(ctx, which, &page)
    }

    fn now(ctx: &QueryCtx, of: Vec<Followed>) -> Result<Vec<Open<Now>>, Error> {
        works::now(ctx, of)
    }

    fn told(
        ctx: &QueryCtx,
        stretches: Vec<Stretch>,
        page: PageRequest,
    ) -> Result<PageRows<(u32, Open<Gist>)>, Error> {
        let stretches: Vec<_> = stretches.into_iter().map(of_conversation).collect();
        let told = gists::between(ctx, &Sight::of(ctx), &stretches, &page)?;
        let items = told.items.iter();
        Ok(PageRows {
            items: items
                .filter_map(|(nth, gist)| Some((*nth, gist_told(gist)?)))
                .collect(),
            next: told.next,
        })
    }

    fn steps(ctx: &QueryCtx, stretches: Vec<Stretch>) -> Result<Vec<Option<u64>>, Error> {
        stretches
            .into_iter()
            .map(of_conversation)
            .map(|stretch| gists::steps(ctx, &stretch))
            .collect()
    }
}

fn of_conversation(stretch: Stretch) -> harness_contract::Stretch {
    harness_contract::Stretch {
        thread: stretch.conversation,
        since: stretch.since,
        to: stretch.to,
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
        GistTold::Ended { text, .. } => text.map(|_| Told::Spoke),
        GistTold::CameBack { call, links, .. } => Some(Told::CameBack { call, links }),
        GistTold::Refused { call, parts } => Some(Told::Refused { call, parts }),
        GistTold::Nodded { .. }
        | GistTold::Unsent { .. }
        | GistTold::Noticed { .. }
        | GistTold::Noted { .. }
        | GistTold::SummedUp => None,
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
