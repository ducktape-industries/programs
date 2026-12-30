//! What model does for the other programs of its network: the `harness-provider` trait, by which they ask
//! a provider and learn whether it answers now, which goes for its old name too, the `model` trait; the
//! `pending` trait, by which they wait for an answer again or stop it; and the `notifier` trait, what stands
//! of its accounts at a glance and the words of what it tells an account's owner.
use std::future::Future;

use ::program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, invalid, wrong_state};
use halo_queue::Delivery;
use harness_provider_trait::{
    Answering, Capability, Feed, HarnessProvider, Provider, Request, Returned, Turns,
};
use notifier_trait::{Change, Drawn, Notifier, Panel, PanelsFor};
use pending_trait::Pending;

use crate::feed::LiveFeed;
use crate::{
    Destination, Model, Op, Purpose, Whose, adapters, destinations, requested, supports, withdrawn,
};

/// A provider is named by its word, or by the program that adapts it.
impl HarnessProvider for Model {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { asked(&ctx, request).await }
    }

    fn returned(_: &Ctx, _: Returned) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Err(wrong_state(
            "model answers with one reply and goes on with none of its calls: ask again with their results",
        )))
    }

    fn answering(
        ctx: &QueryCtx,
        provider: String,
        needs: Option<Capability>,
        _: Option<AccountNumber>,
        _: Option<String>,
    ) -> Result<Answering, Error> {
        let provider = match adapters::word_of(ctx, provider)? {
            Ok(provider) => provider,
            Err(why) => return Ok(Answering::Refused(why)),
        };
        Ok(destinations(ctx, &provider, Purpose::Route, needs)?.answering())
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

    fn turns(_: &QueryCtx, _: String, _: AccountNumber, _: String) -> Result<Turns, Error> {
        Ok(Turns::Replies)
    }

    fn provider(ctx: &QueryCtx, provider: String) -> Result<Option<Provider>, Error> {
        let about = match adapters::named(ctx, &provider)? {
            Some(about) => Some(about),
            None => adapters::about(ctx, &provider)?,
        };
        Ok(about.map(|about| Provider {
            word: about.provider,
            remembers: about.remembers,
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
            if !supports(ctx, &provider, needs)? {
                continue;
            }
            let pool = destinations(ctx, &provider, Purpose::Route, needs)?;
            if pool.never_takes(ctx, &provider, needs, whose)?.is_some() {
                continue;
            }
            if Destination::first(ctx, pool.unlimited.iter(), whose)?.is_some() {
                return Ok(Some(provider));
            }
            match pool.answering() {
                Answering::Now(_) | Answering::Later => later = later.or(Some(provider)),
                Answering::Held(_) | Answering::Refused(_) => held = held.or(Some(provider)),
                Answering::Never => {}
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
