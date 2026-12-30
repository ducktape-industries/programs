//! What model does for the other programs of its network: the `harness-provider` trait, by which they ask
//! a provider and learn whether it answers now, which goes for its old name too, the `model` trait; the
//! `pending` trait, by which they wait for an answer again or stop it; and the `notifier` trait, what stands
//! of its accounts at a glance and the words of what it tells an account's owner.
use std::future::Future;

use ::program::abi::open::{Later, Open};
use ::program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, invalid, wrong_state};
use halo_queue::Delivery;
use harness_provider_trait::{
    Account, Answering, BackBy, Capability, Feed, HarnessProvider, OpenRequest, Provider, Request,
    Returned, Standstill, Turns, UnderWay,
};
use notifier_trait::{Change, Drawn, Notifier, Panel, PanelsFor};
use pending_trait::Pending;
use store::{PageRequest, PageRows};

use crate::feed::LiveFeed;
use crate::{
    ACCOUNTS, Kind, LimitReached, MAX_PAGE, Model, Op, OutOfUse, Purpose, State, Whose, adapters,
    destinations, requested, withdrawn,
};

fn goes_on_with_no_call() -> Error {
    wrong_state(
        "model answers with one reply and goes on with none of its calls: ask again with their results",
    )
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

    fn under_way(_: &Ctx, _: UnderWay) -> impl Future<Output = Result<(), Error>> + 'static {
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
        let whose = match asker {
            Some(_) => Whose::Of(asker),
            None => Whose::Anybodys,
        };
        let pool = destinations(ctx, &provider, Purpose::Route, needs)?;
        pool.answering(ctx, &provider, needs, whose)
    }

    fn waiting(
        ctx: &QueryCtx,
        asker: ProgramId,
        deliveries: Vec<Delivery>,
    ) -> Result<Vec<Delivery>, Error> {
        let mut waiting = Vec::new();
        for id in crate::waiting_calls(ctx)? {
            let call = halo_queue::waiting(ctx, id)?;
            waiting.extend(call.filter(|call| call.requester == asker));
        }
        let mut asked = deliveries;
        asked.retain(|asked| waiting.iter().any(|call| call.delivery == *asked));
        Ok(asked)
    }

    fn feed(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<Option<Feed>, Error> {
        let heard = crate::feeds::live_feed(ctx, &asker, &delivery)?;
        Ok(heard.map(|LiveFeed { lane, node, ask }| Feed { lane, node, ask }))
    }

    fn standstill(ctx: &QueryCtx, provider: String) -> Result<Option<Standstill>, Error> {
        let provider = adapters::word_of(ctx, provider)?.map_err(wrong_state)?;
        let standstill = crate::standstill::of(ctx, &provider)?;
        Ok(standstill.map(|still| Standstill {
            adds_at: vec![still.provider.clone()],
            out: still.out.into_iter().map(out_of_use).collect(),
            limited: still
                .limited
                .map(|LimitReached { until }| harness_provider_trait::LimitReached { until }),
            provider: still.provider,
            provider_name: still.provider_name,
        }))
    }

    fn ready(ctx: &QueryCtx, provider: String) -> Result<u64, Error> {
        match adapters::word_of(ctx, provider)? {
            Ok(provider) => Ok(destinations(ctx, &provider, Purpose::Route, None)?.routable()),
            Err(_) => Ok(0),
        }
    }

    fn accounts(ctx: &QueryCtx, page: PageRequest) -> Result<PageRows<Open<Account>>, Error> {
        let page = page.bounded(u64::from(MAX_PAGE));
        let held = ACCOUNTS.range(ctx, &page)?.map(|((provider, _), kept)| {
            let owner = kept.owner;
            Open::of(&Account { provider, owner })
        });
        Ok(PageRows::from(held))
    }

    fn open_requests(
        ctx: &QueryCtx,
        asker: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    ) -> Result<PageRows<Open<OpenRequest>>, Error> {
        let open = halo_queue::open_calls(ctx, &asker, &delivery, &page)?;
        let open = open.map(|call| {
            Open::of(&OpenRequest {
                number: call.id,
                node: call.node,
                since: call.since,
                waits_for: Later(None),
            })
        });
        Ok(PageRows::from(open))
    }

    fn turns(_: &QueryCtx, _: String, _: AccountNumber, _: String) -> Result<Turns, Error> {
        Ok(Turns::Replies)
    }

    /// No plan of the asker's own: its turns go by the accounts of the pool, which `Status` and `Usage` tell
    /// of.
    fn of(
        ctx: &QueryCtx,
        provider: String,
        _: Option<AccountNumber>,
    ) -> Result<Option<Provider>, Error> {
        let about = match adapters::named(ctx, &provider)? {
            Some(about) => Some(about),
            None => adapters::about(ctx, &provider)?,
        };
        let Some(about) = about else {
            return Ok(None);
        };
        let adapter = adapters::of(ctx, &about.provider)?.ok();
        Ok(Some(Provider {
            word: about.provider,
            remembers: about.remembers,
            name: Later(Some(about.name)),
            naming: Later(about.naming),
            adapter: Later(adapter.map(|adapter| adapter.program)),
            plans: Later(Vec::new()),
            reads: Later(None),
        }))
    }

    fn choice(
        ctx: &QueryCtx,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
    ) -> Result<Option<String>, Error> {
        let whose = Whose::Of(asker);
        let (mut later, mut held) = (None, None);
        for provider in adapters::providers(ctx)? {
            let pool = destinations(ctx, &provider, Purpose::Route, needs)?;
            match pool.answering(ctx, &provider, needs, whose)? {
                Answering::Now(_) => return Ok(Some(provider)),
                Answering::Later => later = later.or(Some(provider)),
                Answering::Held(_) => held = held.or(Some(provider)),
                Answering::Refused(_) | Answering::Never => {}
            }
        }
        Ok(later.or(held))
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

async fn asked(ctx: &Ctx, request: Request) -> Result<(), Error> {
    let Request {
        provider,
        needs,
        head,
        body,
        delivery,
        ..
    } = request;
    let provider = adapters::word_of(ctx, provider)?.map_err(wrong_state)?;
    requested(ctx, provider, needs, head, body, delivery).await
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
