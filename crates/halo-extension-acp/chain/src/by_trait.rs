//! What acp does for harness, or whoever else asks a model: the `model` trait, whose turns are whole
//! here, since the command keeps the talk and does the work itself, and the `pending` trait, by which a
//! turn is taken back.
use std::future::Future;

use ::program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, code, invalid};
use abi::role::halo::http::{Method, Response};
use halo_queue::Delivery;
use model_trait::{Answering, Capability, Feed, Provider, Request, Returned, Turns};
use model_wire::{LISTED, MODELS, Offered, TURN};
use pending_trait::Pending;
use store::PageRequest;

use crate::{Acp, ITS_OWN_CHOICE, TALKS, TIES, turns};

impl model_trait::Model for Acp {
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
        std::future::ready(turns::returned(ctx, &delivery, call, result))
    }

    /// A computer that sleeps is waited for here, so a request is always taken.
    fn answering(_: &QueryCtx, _: String, needs: Option<Capability>) -> Result<Answering, Error> {
        Ok(match needs {
            None => Answering::Now(1),
            Some(Capability::Image) => Answering::Never,
        })
    }

    fn waits(ctx: &QueryCtx, asker: ProgramId, delivery: Delivery) -> Result<bool, Error> {
        let one = PageRequest::first(1);
        let open = halo_queue::open_calls(ctx, &asker, &delivery, &one)?;
        match open.items.first() {
            Some(call) => turns::has_begun(ctx, call.id).map(|has_begun| !has_begun),
            None => Ok(false),
        }
    }

    fn feed(_: &QueryCtx, _: ProgramId, _: Delivery) -> Result<Option<Feed>, Error> {
        Ok(None)
    }

    fn turns(
        ctx: &QueryCtx,
        _: String,
        agent: AccountNumber,
        talk: String,
    ) -> Result<Turns, Error> {
        let remembered = TALKS.get(ctx, &(agent, talk))?;
        let since = TIES.get(ctx, &agent)?.map(|tie| tie.since);
        let knows_the_talk = remembered.is_some_and(|talk| Some(talk.since) == since);
        Ok(Turns::Whole { knows_the_talk })
    }

    fn provider(_: &QueryCtx, _: String) -> Result<Option<Provider>, Error> {
        Ok(Some(Provider { remembers: None }))
    }

    /// None: an agent works through acp only where its settings name it.
    fn choice(
        _: &QueryCtx,
        _: Option<Capability>,
        _: Option<AccountNumber>,
    ) -> Result<Option<String>, Error> {
        Ok(None)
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

async fn asked(ctx: &Ctx, request: Request) -> Result<(), Error> {
    let Request {
        needs,
        head,
        body,
        delivery,
        ..
    } = request;
    if needs.is_some() {
        return Err(Error::new(
            code::UNSUPPORTED,
            "an agent somebody brought draws no pictures",
        ));
    }
    let named = head.target.strip_prefix(MODELS);
    match (&head.method, head.target.as_str(), named) {
        (Method::Post, TURN, _) => turns::asked(ctx, body, delivery).await,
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
                provider: ctx.env().program.clone(),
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
