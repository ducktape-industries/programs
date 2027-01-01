//! What acp does for harness, or whoever else asks for an agent's turn: the `harness-provider` trait, whose
//! turns are whole here, since the command keeps the talk and does the work itself, the `pending` trait,
//! by which a turn is taken back, and the `placed` trait, by which halo tells it of a computer that takes
//! less of its work. As a `subscriber` it hears of a talk that is over. And for whoever offers a person to
//! agree ahead, the `ahead` trait: which agent a step asked about is of.
use std::future::Future;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, ProgramId, QueryCtx, code, invalid};
use abi::open::{Later, Open};
use abi::role::halo::MAX_PAGE;
use abi::role::halo::http::{Method, Response};
use ahead_trait::Ahead;
use halo_queue::Delivery;
use harness_provider_trait::{
    Answering, Capability, Feed, HarnessProvider, Provider, Request, Returned, Turns, Waits,
};
use model_wire::{LISTED, MODELS, Offered, TURN};
use pending_trait::Pending;
use placed_trait::Placed;
use store::PageRequest;
use subscriber_trait::{Announcement, Subscriber};

use crate::commands::{Stands, stands};
use crate::{Acp, ITS_OWN_CHOICE, Op, adapters, hiding, plans, questions, staying, turns};

fn waits(ctx: &QueryCtx, asker: &ProgramId, delivery: Delivery) -> Result<Option<Waits>, Error> {
    let one = PageRequest::first(1);
    let open = halo_queue::open_calls(ctx, asker, &delivery, &one)?;
    let Some(call) = open.items.into_iter().next() else {
        return Ok(None);
    };
    if turns::has_begun(ctx, call.id)? {
        return Ok(None);
    }
    let on = match call.node {
        Some(node) => Some(node),
        None => turns::waits_for(ctx, call.id)?,
    };
    Ok(Some(Waits { delivery, on }))
}

impl HarnessProvider for Acp {
    fn request(ctx: &Ctx, request: Request) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { asked(&ctx, request).await }
    }

    fn returned(
        ctx: &Ctx,
        returned: Returned,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let Returned {
            delivery,
            call,
            result,
        } = returned;
        std::future::ready(match result {
            Some(result) => turns::returned(ctx, &delivery, call, result),
            None => turns::goes_on_without(ctx, &delivery, call),
        })
    }

    /// A computer that sleeps is waited for here, so it says no word of that.
    fn answering(
        ctx: &QueryCtx,
        provider: String,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
        talk: Option<String>,
    ) -> Result<Answering, Error> {
        if needs == Some(Capability::Image) {
            return Ok(Answering::Never);
        }
        let Some(agent) = asker else {
            return Ok(Answering::Now(1));
        };
        Ok(match stands(ctx, agent, &provider, talk.as_deref())? {
            Stands::At(_) | Stands::AnyOf { .. } => Answering::Now(1),
            Stands::Awaits(why) => Answering::Held(why),
            Stands::Refused(why) => Answering::Refused(why),
        })
    }

    fn turns(
        ctx: &QueryCtx,
        provider: String,
        agent: AccountNumber,
        talk: String,
    ) -> Result<Turns, Error> {
        let stands = stands(ctx, agent, &provider, Some(&talk))?;
        let knows_the_talk = matches!(stands, Stands::At(_));
        Ok(Turns::Whole { knows_the_talk })
    }

    fn waiting(
        ctx: &QueryCtx,
        asker: ProgramId,
        deliveries: Vec<Delivery>,
    ) -> Result<Vec<Waits>, Error> {
        let mut waiting = Vec::new();
        for delivery in deliveries {
            waiting.extend(waits(ctx, &asker, delivery)?);
        }
        Ok(waiting)
    }

    fn feed(_: &QueryCtx, _: ProgramId, _: Delivery) -> Result<Option<Feed>, Error> {
        Ok(None)
    }

    fn of(
        ctx: &QueryCtx,
        provider: String,
        asker: Option<AccountNumber>,
    ) -> Result<Option<Provider>, Error> {
        let stands = asker
            .map(|agent| stands(ctx, agent, &provider, None))
            .transpose()?;
        let plans = match &stands {
            Some(stands) => plans::of(ctx, stands)?,
            None => Vec::new(),
        };
        let reads = adapters::reads(ctx, &provider, stands.as_ref())?;
        let hides_steps = asker.map(|agent| hiding::hides(ctx, agent));
        let switches_hiding = asker.zip(hides_steps).map(|(agent, is_hidden)| {
            let hidden = !is_hidden;
            abi::encode(&Op::HideSteps { agent, hidden })
        });
        Ok(Some(Provider {
            word: provider,
            remembers: None,
            name: Later(None),
            naming: Later(None),
            adapter: Later(None),
            plans: Later(plans.iter().map(Open::of).collect()),
            reads: Later(Some(reads)),
            accounts: Later(None),
            standstill: Later(None),
            hides_steps: Later(hides_steps),
            takes: Later(None),
            closing_ends: Later(Some(subscriptions_trait::seated(ctx).is_some())),
            switches_hiding: Later(switches_hiding),
        }))
    }

    fn draws(
        _: &QueryCtx,
        provider: String,
        _: Vec<Vec<u8>>,
        _: Option<String>,
    ) -> Result<Result<String, String>, Error> {
        Ok(Err(format!("{provider} draws no pictures")))
    }
}

impl Ahead for Acp {
    fn asked_for(ctx: &QueryCtx, key: &str) -> Result<Option<AccountNumber>, Error> {
        questions::for_whom(ctx, key)
    }
}

impl Pending for Acp {
    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { turns::withdrawn(&ctx, delivery).await }
    }
}

impl Placed for Acp {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { turns::lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

impl Subscriber for Acp {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        staying::heard(ctx, &activity)
    }
}

async fn asked(ctx: &Ctx, request: Request) -> Result<(), Error> {
    if request.needs.is_some() {
        return Err(Error::new(
            code::UNSUPPORTED,
            "an agent somebody brought draws no pictures",
        ));
    }
    let head = &request.head;
    let named = head.target.strip_prefix(MODELS);
    match (&head.method, head.target.as_str(), named) {
        (Method::Post, TURN, _) => turns::asked(ctx, request).await,
        (Method::Get, LISTED, _) => {
            let offered = Offered {
                id: ITS_OWN_CHOICE.to_owned(),
                name: "The agent's own choice".to_owned(),
                priority: None,
                draws: false,
            };
            answered(ctx, &vec![offered])
        }
        (Method::Get, _, Some(_)) => {
            let model = model_wire::Model {
                provider: request.provider,
                window: None,
                pictures: None,
            };
            answered(ctx, &model)
        }
        (method, target, _) => Err(invalid(format!(
            "an agent somebody brought is asked for a turn, POST {TURN}, never for {} {target}",
            method.as_str()
        ))),
    }
}

fn answered(ctx: &Ctx, said: &impl serde::Serialize) -> Result<(), Error> {
    let response = Response {
        status: 200,
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: serde_json::to_vec(said).map_err(|error| invalid(error.to_string()))?,
    };
    ctx.set_return_data(abi::encode(&response));
    Ok(())
}
