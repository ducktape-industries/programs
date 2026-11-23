//! A conversation changes its model only when the destination has answered on its existing history.
use crate::agents::{Agent, thread};
use crate::state::{MODEL_KEPT, THREADS};
use crate::{Body, Configured, Context, ModelChange, ModelChangeState, ModelKept, Op, ThreadRow};
use ::program::{Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use store::Map;

pub(crate) const CHANGES: Map<u64, ModelChange> = Map::new("model-change/");

pub(crate) fn read(ctx: &QueryCtx, id: u64) -> Result<Option<ModelChange>, Error> {
    CHANGES.get(ctx, &id)
}

pub(crate) fn active(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(read(ctx, id)?.is_some_and(|change| {
        matches!(
            change.state,
            ModelChangeState::Pending | ModelChangeState::Prepared
        )
    }))
}

pub(crate) fn request(
    ctx: &Ctx,
    id: u64,
    expected: ModelKept,
    destination: ModelKept,
    compact: bool,
) -> Result<(), Error> {
    let mut row = thread(ctx, id)?;
    if row.closed {
        return Err(wrong_state("a closed conversation cannot change model"));
    }
    if row.paused() {
        return Err(wrong_state(
            "resolve the unfinished provider-hosted continuation before changing model",
        ));
    }
    let current = MODEL_KEPT.get(ctx, &id)?;
    if current.as_ref() != Some(&expected) {
        return Err(wrong_state("the conversation's kept model changed"));
    }
    let malformed = destination.model.trim().is_empty()
        || destination.provider.trim().is_empty()
        || destination.max_tokens == 0
        || destination.compact_at == Some(0)
        || destination.service.is_some();
    if malformed {
        return Err(wrong_state(
            "destination needs a model, provider and positive output/context settings; services are selected by the provider route",
        ));
    }
    if crate::state::PROVIDER_ROUTES
        .get(ctx, &destination.provider)?
        .is_none()
    {
        return Err(wrong_state(format!(
            "harness has no route for provider {}: a destination names a provider SetRoute routed",
            destination.provider
        )));
    }
    if expected == destination {
        return Err(wrong_state("the conversation already keeps those settings"));
    }
    if active(ctx, id)? {
        return Err(wrong_state("a model change is already pending"));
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
    crate::routes::released(ctx, id);
    let text = format!(
        "Model change requested: {}. The conversation and tool calls stay here; incompatible private reasoning is not transferred, and foreign hosted-tool/citation blocks are rendered as readable text.",
        changes(&change.expected, &change.destination)
    );
    let author = crate::resume::own_account(ctx)?;
    crate::turns::say(ctx, &mut row, Body::Post { author, text })?;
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
        Option<String>,
        crate::config::ToolContinuation,
        bool,
    ),
    Error,
> {
    let (source, pin, instruction, continuation) =
        crate::kept::configured_for(ctx, row, &agent.path)?;
    let Some(mut change) = read(ctx, row.id)?.filter(|change| {
        matches!(
            change.state,
            ModelChangeState::Pending | ModelChangeState::Prepared
        )
    }) else {
        return Ok((source, pin, instruction, continuation, false));
    };
    if row.paused() {
        return Ok((source, pin, instruction, continuation, false));
    }
    let destination = crate::kept::laid(ctx, source.clone(), change.destination.clone())?;
    let unready = match &destination {
        Configured::Routed { route, .. } => route
            .iter()
            .any(|service| service.wire == crate::Wire::AnthropicMessages)
            .then(|| "model changes require the lane-aware harness wire; the legacy Messages route cannot safely convert foreign history".to_owned()),
        Configured::NoRoute { provider, .. } => Some(format!(
            "the destination provider {provider} has no route in harness"
        )),
        _ => None,
    };
    if let Some(reason) = unready {
        crate::turns::give_up(ctx, row, reason)?;
        return Ok((source, pin, instruction, continuation, false));
    }
    let Configured::Routed { window, .. } = &destination else {
        return Ok((destination, pin, instruction, continuation, false));
    };
    if *window == crate::Window::Unasked {
        return Ok((destination, pin, instruction, continuation, false));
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
        return Ok((source, pin, instruction, continuation, true));
    }
    if change.state == ModelChangeState::Pending {
        change.state = ModelChangeState::Prepared;
        CHANGES.put(ctx, &row.id, &change);
        crate::turns::unseal(ctx, row)?;
    }
    Ok((destination, pin, instruction, continuation, false))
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
    crate::turns::unseal(ctx, row)?;
    crate::turns::append(
        ctx,
        row,
        Body::Notice {
            text: format!(
                "Model change applied: {}; destination answered at frame {}. Same conversation, original history and tool-result delivery retained.",
                changes(&change.expected, &change.destination),
                row.frames
            ),
        },
    )?;
    Ok(())
}

pub(crate) fn changes(from: &ModelKept, to: &ModelKept) -> String {
    let named = |kept: &ModelKept| format!("{}/{}", kept.provider, kept.model);
    let mut parts = vec![match named(from) == named(to) {
        true => format!("model unchanged ({})", named(to)),
        false => format!("model {} → {}", named(from), named(to)),
    }];
    let settings = [
        (
            "max_tokens",
            Some(from.max_tokens.to_string()),
            Some(to.max_tokens.to_string()),
        ),
        (
            "thinking",
            from.thinking.map(|thinking| thinking.word().to_owned()),
            to.thinking.map(|thinking| thinking.word().to_owned()),
        ),
        (
            "compact_at",
            from.compact_at.map(|tokens| tokens.to_string()),
            to.compact_at.map(|tokens| tokens.to_string()),
        ),
        ("service", from.service.clone(), to.service.clone()),
    ];
    let shown = |value: Option<String>| value.unwrap_or_else(|| "default".to_owned());
    for (name, before, after) in settings {
        if before != after {
            parts.push(format!("{name} {} → {}", shown(before), shown(after)));
        }
    }
    parts.join(", ")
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
