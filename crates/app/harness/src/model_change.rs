//! A conversation changes its model only when the destination has answered on its existing history.
use crate::agents::{Agent, thread};
use crate::gate::Act;
use crate::state::{MODEL_KEPT, THREADS};
use crate::{
    Body, Configured, Context, HarnessNotice, ModelChange, ModelChangeState, ModelKept, Op,
    ThreadRow,
};
use ::program::{Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use store::Map;

pub(crate) const CHANGES: Map<u64, ModelChange> = Map::new("model-change/");

pub(crate) fn read(ctx: &QueryCtx, id: u64) -> Result<Option<ModelChange>, Error> {
    CHANGES.get(ctx, &id)
}

fn under_way(state: &ModelChangeState) -> bool {
    matches!(
        state,
        ModelChangeState::Pending | ModelChangeState::Prepared
    )
}

fn named(kept: &ModelKept) -> String {
    format!("{} on {}", kept.model, kept.provider)
}

pub(crate) fn active(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(read(ctx, id)?.is_some_and(|change| under_way(&change.state)))
}

pub(crate) fn request(
    ctx: &Ctx,
    id: u64,
    expected: ModelKept,
    destination: ModelKept,
    compact: bool,
) -> Result<(), Error> {
    let mut row = thread(ctx, id)?;
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, Some(row.manager), Act::Run)?;
    }
    if row.closed {
        return Err(wrong_state("a closed conversation cannot change model"));
    }
    if row.paused() {
        return Err(wrong_state(
            "resolve the unfinished provider-hosted continuation before changing model",
        ));
    }
    let under_way = read(ctx, id)?.filter(|change| under_way(&change.state));
    if let Some(change) = under_way {
        let asks_the_same = change.destination == destination && change.compact == compact;
        return match asks_the_same {
            true => Ok(()),
            false => Err(wrong_state(format!(
                "{} asked for {} at block {}, and that change is under way: ask again once it is applied or has failed",
                crate::agents::name_of(ctx, &change.requested_by),
                named(&change.destination),
                change.requested_at,
            ))),
        };
    }
    let current = MODEL_KEPT.get(ctx, &id)?;
    let changes_nothing = current.as_ref() == Some(&destination) && !compact;
    if changes_nothing {
        return Ok(());
    }
    if current.as_ref() != Some(&expected) {
        return Err(wrong_state(match &current {
            Some(kept) => format!(
                "the conversation's model changed since: it runs {} now, not {}",
                named(kept),
                named(&expected),
            ),
            None => format!(
                "the conversation keeps no model now, not {}",
                named(&expected)
            ),
        }));
    }
    let malformed = destination.model.trim().is_empty()
        || destination.provider.trim().is_empty()
        || destination.max_tokens == 0
        || destination.compact_at == Some(0)
        || destination.service.is_some();
    if malformed {
        return Err(wrong_state(
            "destination needs a model, provider and positive output/context settings; model picks the account",
        ));
    }
    if model_wire::adapt::Provider::named(&destination.provider).is_none() {
        return Err(wrong_state(format!(
            "model serves no provider {}: a destination names one of {}",
            destination.provider,
            model_wire::adapt::Provider::ALL
                .map(model_wire::adapt::Provider::word)
                .join(", ")
        )));
    }
    let change = ModelChange {
        expected,
        destination,
        requested_by: ctx.sender()?,
        requested_at: ctx.env().height,
        compact,
        state: ModelChangeState::Pending,
    };
    CHANGES.put(ctx, &id, &change);
    crate::state::MODEL_FAILURES.remove(ctx, &id);
    crate::state::RETRIES.remove(ctx, &id);
    crate::idle_compaction::ended(ctx, id);
    crate::routes::released(ctx, id);
    let notice = HarnessNotice::ModelChange {
        from: change.expected.clone(),
        to: change.destination.clone(),
    };
    crate::turns::say(ctx, &mut row, Body::Harness { notice })?;
    THREADS.put(ctx, &id, &row);
    let next = Op::Resume { thread: id };
    ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    Ok(())
}

pub(crate) fn configured(
    ctx: &ExecCtx,
    row: &mut ThreadRow,
    agent: &Agent,
) -> Result<
    (
        Configured,
        crate::config::Pin,
        crate::config::ToolContinuation,
        bool,
    ),
    Error,
> {
    let (source, pin, continuation) = crate::kept::configured_for(ctx, row, &agent.path)?;
    let Some(mut change) = read(ctx, row.id)?.filter(|change| under_way(&change.state)) else {
        return Ok((source, pin, continuation, false));
    };
    if row.paused() {
        return Ok((source, pin, continuation, false));
    }
    let destination = crate::kept::laid(ctx, source.clone(), change.destination.clone())?;
    let Configured::Provided { window, .. } = &destination else {
        return Ok((destination, pin, continuation, false));
    };
    if *window == crate::Window::Unasked {
        return Ok((destination, pin, continuation, false));
    }
    let crowded = match (row.context, window.tokens()) {
        (Context::Overflowed, _) => true,
        (Context::Measured(tokens), Some(window)) => {
            tokens.saturating_add(u64::from(change.destination.max_tokens)) > window
        }
        _ => false,
    };
    let compact_source = change.state == ModelChangeState::Pending && (change.compact || crowded);
    if compact_source {
        return Ok((source, pin, continuation, true));
    }
    if change.state == ModelChangeState::Pending {
        change.state = ModelChangeState::Prepared;
        CHANGES.put(ctx, &row.id, &change);
        crate::turns::unseal(row);
    }
    Ok((destination, pin, continuation, false))
}

pub(crate) fn prepared(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if let Some(mut change) =
        read(ctx, id)?.filter(|change| change.state == ModelChangeState::Pending)
    {
        change.state = ModelChangeState::Prepared;
        CHANGES.put(ctx, &id, &change);
    }
    Ok(())
}

pub(crate) fn failed(ctx: &ExecCtx, id: u64, reason: String) -> Result<bool, Error> {
    let Some(mut change) = read(ctx, id)?.filter(|change| {
        matches!(
            change.state,
            ModelChangeState::Pending | ModelChangeState::Prepared
        )
    }) else {
        return Ok(false);
    };
    change.state = ModelChangeState::Failed { reason };
    CHANGES.put(ctx, &id, &change);
    crate::state::MODEL_FAILURES.remove(ctx, &id);
    crate::state::RETRIES.remove(ctx, &id);
    Ok(true)
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    row: &mut ThreadRow,
    provider: &str,
    model: &str,
) -> Result<(), Error> {
    let Some(mut change) =
        read(ctx, row.id)?.filter(|change| change.state == ModelChangeState::Prepared)
    else {
        return Ok(());
    };
    let destination = change.destination.provider == provider && change.destination.model == model;
    if !destination {
        let reason = format!(
            "destination {}/{} was requested but {provider}/{model} answered",
            change.destination.provider, change.destination.model
        );
        change.state = ModelChangeState::Failed { reason };
        CHANGES.put(ctx, &row.id, &change);
        return Ok(());
    }
    MODEL_KEPT.put(ctx, &row.id, &change.destination);
    change.state = ModelChangeState::Applied { frame: row.frames };
    CHANGES.put(ctx, &row.id, &change);
    crate::state::RETRIES.remove(ctx, &row.id);
    crate::turns::unseal(row);
    crate::turns::append(
        ctx,
        row,
        Body::Notice {
            text: format!(
                "Model change applied: {}; destination answered at frame {}. Same conversation, original history and tool-result delivery retained.",
                crate::wire::notice::model_changes(&change.expected, &change.destination),
                row.frames
            ),
        },
    )?;
    Ok(())
}

pub(crate) fn overflowed(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if let Some(mut change) =
        read(ctx, id)?.filter(|change| change.state == ModelChangeState::Prepared)
    {
        change.state = ModelChangeState::Pending;
        change.compact = true;
        CHANGES.put(ctx, &id, &change);
    }
    Ok(())
}
