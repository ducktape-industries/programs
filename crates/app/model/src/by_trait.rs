//! What model does for the other programs of its network: the `harness-provider` trait, by which they ask
//! a provider and learn whether it answers now, which goes for its old name too, the `model` trait; the
//! `sealed-asks` trait, by which they ask one with words that nobody on the network reads; the
//! `pending` trait, by which they wait for an answer again or stop it; the `notifier` trait, what stands of
//! its accounts at a glance and the words of what it tells an account's owner; and the `placed` trait, by
//! which halo tells it of a computer that takes less of its work.
use std::future::Future;

use ::program::abi::open::Later;
use ::program::abi::role::halo::http::{Head, Method};
use ::program::{AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx, invalid, wrong_state};
use abi::role::halo::MAX_PAGE;
use halo_queue::Delivery;
use harness_provider_trait::{
    Accounts, Answering, BackBy, Capability, Feed, HarnessProvider, Provider, Request, Returned,
    Standstill, Turns, Waits,
};
use model_adapter_trait::About;
use notifier_trait::{Change, Drawn, Notifier, Panel, PanelsFor};
use pending_trait::Pending;
use placed_trait::Placed;
use sealed_asks_trait::{Lookup, Own, SealedAsks};

use crate::feed::LiveFeed;
use crate::{
    ACCOUNTS, Ask, Kind, LimitReached, Model, Op, OutOfUse, OwnAsk, Purpose, State, Whose,
    adapters, asked_of, cleared, destinations, own, requested, steered, supports, withdrawn,
};

fn goes_on_with_no_call() -> Error {
    wrong_state(
        "model answers with one reply and goes on with none of its calls: ask again with their results",
    )
}

fn whose(asker: Option<AccountNumber>) -> Whose {
    match asker {
        Some(_) => Whose::Of(asker),
        None => Whose::Anybodys,
    }
}

/// A provider by its word, what its program says of it, and how many accounts of it there are.
struct Known {
    word: String,
    about: Option<About>,
    held: u64,
}

impl Model {
    /// One whose program is gone is known by the accounts that are left of it.
    fn known(ctx: &QueryCtx, provider: String) -> Result<Option<Known>, Error> {
        let about = match adapters::named(ctx, &provider)? {
            Some(about) => Some(about),
            None => adapters::about(ctx, &provider)?,
        };
        let word = about.as_ref().map(|about| about.provider.clone());
        let word = word.unwrap_or(provider);
        let held = ACCOUNTS.scan(ctx, ACCOUNTS.prefix_of(&word))?.len() as u64;
        let is_known = about.is_some() || held > 0;
        Ok(is_known.then_some(Known { word, about, held }))
    }
}

/// A provider is named by its word, or by the program that adapts it.
impl HarnessProvider for Model {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { asked(&ctx, request).await }
    }

    fn returned(_: &Ctx, _: Returned) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Err(goes_on_with_no_call()))
    }

    fn answering(
        ctx: &QueryCtx,
        provider: String,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
        _: Option<String>,
    ) -> Result<Answering, Error> {
        let provider = match adapters::word_of(ctx, provider)? {
            Ok(provider) => provider,
            Err(why) => return Ok(Answering::Refused(why)),
        };
        let pool = destinations(ctx, &provider, Purpose::Route, needs)?;
        pool.answering(ctx, &provider, needs, whose(asker))
    }

    fn waiting(
        ctx: &QueryCtx,
        asker: ProgramId,
        deliveries: Vec<Delivery>,
    ) -> Result<Vec<Waits>, Error> {
        let mut waiting = Vec::new();
        for id in crate::waiting_calls(ctx)? {
            let call = halo_queue::waiting(ctx, id)?;
            waiting.extend(call.filter(|call| call.requester == asker));
        }
        let mut asked = deliveries;
        asked.retain(|asked| waiting.iter().any(|call| call.delivery == *asked));
        let waits = asked
            .into_iter()
            .map(|delivery| Waits { delivery, on: None });
        Ok(waits.collect())
    }

    fn feed(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<Option<Feed>, Error> {
        let heard = crate::feeds::live_feed(ctx, &asker, &delivery)?;
        Ok(heard.map(|LiveFeed { lane, node, ask }| Feed { lane, node, ask }))
    }

    fn turns(_: &QueryCtx, _: String, _: AccountNumber, _: String) -> Result<Turns, Error> {
        Ok(Turns::Replies)
    }

    /// No plan of the asker's own: its turns go by the accounts of the pool, which `Status` and `Usage` tell
    /// of.
    fn of(
        ctx: &QueryCtx,
        provider: String,
        asker: Option<AccountNumber>,
    ) -> Result<Option<Provider>, Error> {
        let Some(Known { word, about, held }) = Self::known(ctx, provider)? else {
            return Ok(None);
        };
        let pool = destinations(ctx, &word, Purpose::Route, None)?;
        let ready = pool.routable();
        let takes = pool.with_room(ctx, whose(asker))?;
        let standstill = crate::standstill::of(ctx, &word, pool)?;
        let adapter = adapters::of(ctx, &word)?.ok();
        Ok(Some(Provider {
            remembers: about.as_ref().and_then(|about| about.remembers),
            name: Later(about.as_ref().map(|about| about.name.clone())),
            naming: Later(about.and_then(|about| about.naming)),
            adapter: Later(adapter.map(|adapter| adapter.program)),
            plans: Later(Vec::new()),
            reads: Later(None),
            accounts: Later(Some(Accounts { held, ready })),
            standstill: Later(standstill.map(standstill_told)),
            hides_steps: Later(None),
            takes: Later(Some(takes)),
            closing_ends: Later(None),
            switches_hiding: Later(None),
            word,
        }))
    }

    fn providers(
        ctx: &QueryCtx,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
    ) -> Result<Vec<Provider>, Error> {
        let whose = whose(asker);
        let mut ranked = Vec::new();
        for word in adapters::with_an_account(ctx)? {
            if !supports(ctx, &word, needs)? {
                continue;
            }
            let pool = destinations(ctx, &word, Purpose::Route, needs)?;
            let rank = match pool.answering(ctx, &word, needs, whose)? {
                Answering::Now(_) => 0u8,
                Answering::Later => 1,
                Answering::Held(_) => 2,
                Answering::Refused(_) | Answering::Never => match asker {
                    Some(_) => continue,
                    None => 3,
                },
            };
            ranked.push((rank, word));
        }
        ranked.sort();
        let mut providers = Vec::new();
        for (_, word) in ranked {
            providers.extend(Self::of(ctx, word, None)?);
        }
        Ok(providers)
    }

    fn draws(
        ctx: &QueryCtx,
        provider: String,
        offered: Vec<Vec<u8>>,
        asked: Option<String>,
    ) -> Result<Result<String, String>, Error> {
        let provider = match adapters::word_of(ctx, provider)? {
            Ok(provider) => provider,
            Err(why) => return Ok(Err(why)),
        };
        match adapters::of(ctx, &provider)? {
            Ok(adapter) => model_adapter_trait::draws(ctx, adapter.program, offered, asked),
            Err(why) => Ok(Err(why)),
        }
    }
}

/// A request whose words are encrypted is asked of the same pool.
impl SealedAsks for Model {
    fn request_own(
        ctx: &Ctx,
        request: Request,
        own: Own,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let own = own::ask(&ctx, own, None, &request.delivery)?;
            asked_with(&ctx, request, Some(own)).await
        }
    }

    fn look_up_own(
        ctx: &Ctx,
        provider: String,
        lookup: Lookup,
        own: Own,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let own = own::ask(&ctx, own, Some(lookup), &delivery)?;
            let request = Request {
                provider,
                talk: None,
                needs: None,
                head: looked_up(),
                body: Vec::new(),
                delivery,
            };
            asked_with(&ctx, request, Some(own)).await
        }
    }

    fn own_rests(ctx: &ExecCtx, agent: AccountNumber, talk: String) -> Result<(), Error> {
        own::rests(ctx, (agent, talk))
    }

    fn own_said(
        ctx: &ExecCtx,
        agent: AccountNumber,
        talk: String,
        words: String,
    ) -> Result<(), Error> {
        own::said(ctx, (agent, talk), words)
    }

    fn own_answered_on(
        ctx: &QueryCtx,
        provider: String,
        person: AccountNumber,
        agent: AccountNumber,
    ) -> Result<Option<Vec<Vec<u8>>>, Error> {
        if Self::known(ctx, provider.clone())?.is_none() {
            return Ok(None);
        }
        let Ok(provider) = adapters::word_of(ctx, provider)? else {
            return Ok(Some(Vec::new()));
        };
        let whose = Whose::own(ctx, &provider, (person, agent))?;
        whose.taken_on(ctx, &provider).map(Some)
    }

    fn answered_at(
        ctx: &QueryCtx,
        asker: ProgramId,
        delivery: Delivery,
    ) -> Result<Option<Vec<u8>>, Error> {
        own::answered_at(ctx, &asker, &delivery)
    }

    fn own_held(ctx: &QueryCtx, agent: AccountNumber, talk: String) -> Result<bool, Error> {
        own::is_held(ctx, &(agent, talk))
    }
}

fn standstill_told(still: crate::Standstill) -> Standstill {
    let limited = still.limited;
    Standstill {
        adds_at: vec![still.provider],
        limited: limited
            .map(|LimitReached { until }| harness_provider_trait::LimitReached { until }),
        out: still.out.into_iter().map(out_of_use).collect(),
    }
}

fn out_of_use(OutOfUse { account, .. }: OutOfUse) -> harness_provider_trait::OutOfUse {
    harness_provider_trait::OutOfUse {
        owner: account.owner,
        back_by: match account.kind {
            Kind::None => BackBy::Nothing,
            Kind::Key => BackBy::Key,
            Kind::Grant => BackBy::SignIn,
        },
        is_only_down: matches!(account.state, State::Failed(_)),
        mended_at: vec![account.provider, account.name],
    }
}

impl Notifier for Model {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }

    fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
        crate::panels::panels(ctx, of)
    }
}

impl Pending for Model {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Some(whole) = answered_whole(&op) else {
                return Err(invalid(
                    "a name is given to a request that is answered whole",
                ));
            };
            let delivery = Delivery::Named { name };
            asked(&ctx, Request { delivery, ..whole }).await
        }
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(answered_whole(op).is_some())
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { withdrawn(&ctx, delivery).await }
    }
}

impl Placed for Model {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            match halo_queue::placed_on(&ctx, &node)? {
                Some(slot) => steered::told_whom_it_answers(&ctx, &slot).map(drop),
                None => cleared(&ctx, node, u64::from(MAX_PAGE)).await.map(drop),
            }
        }
    }
}

/// A look-up asks no provider, so what stands where a request names what it asks says only that.
fn looked_up() -> Head {
    Head {
        method: Method::Get,
        target: "/look-up".to_owned(),
        headers: Vec::new(),
    }
}

async fn asked(ctx: &Ctx, request: Request) -> Result<(), Error> {
    asked_with(ctx, request, None).await
}

async fn asked_with(ctx: &Ctx, request: Request, own: Option<OwnAsk>) -> Result<(), Error> {
    let Request {
        provider,
        needs,
        head,
        body,
        delivery,
        ..
    } = request;
    let provider = adapters::word_of(ctx, provider)?.map_err(wrong_state)?;
    let ask = Ask {
        own: Later(own),
        ..asked_of(provider, head, body)
    };
    requested(ctx, ask, needs, delivery).await
}

fn answered_whole(op: &[u8]) -> Option<Request> {
    let request = match abi::decode(op).ok()? {
        Op::Request {
            provider,
            head,
            body,
            delivery,
            ..
        } => Request {
            provider,
            talk: None,
            needs: None,
            head,
            body,
            delivery,
        },
        Op::RequestFor {
            provider,
            capability,
            head,
            body,
            delivery,
        } => Request {
            provider,
            talk: None,
            needs: Some(capability),
            head,
            body,
            delivery,
        },
        _ => return None,
    };
    request.delivery.whole().then_some(request)
}
