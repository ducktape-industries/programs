//! The model a conversation keeps (`state::MODEL_KEPT`): the first configuration harness routed for it, by the size of
//! its work where the file names one for that (`sizes`), written as it opens, or for one open since before this was
//! kept at its next turn. Agents that keep their own talk take their current settings on the next
//! turn, unless somebody chose a model for this conversation.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_role::AccountNumber;
use store::{PageRequest, PageResponse};

use crate::agents::{Agent, card, configured_file, configured_pinned, provided};
use crate::config::Pin;
use crate::state::{BY_AGENT, MODEL_KEPT};
use crate::threads::lasting;
use crate::{AgentSetup, Config, Configured, ConversationModel, ModelKept, ThreadRow, Window};

fn of(configured: &Configured) -> Option<ModelKept> {
    let Configured::Provided {
        config, provider, ..
    } = configured
    else {
        return None;
    };
    Some(ModelKept {
        model: config.model.clone(),
        max_tokens: config.max_tokens,
        thinking: config.thinking,
        compact_at: config.compact_at,
        provider: provider.clone(),
        service: None,
    })
}

pub(crate) fn front(ctx: &QueryCtx, path: &str) -> Result<Option<ModelKept>, Error> {
    let (configured, _) = configured_pinned(ctx, path)?;
    Ok(of(&configured))
}

pub(crate) fn opened(ctx: &ExecCtx, agent: &Agent, id: u64, place: &str) -> Result<(), Error> {
    let kept = match crate::sizes::opened(ctx, agent, id, place)? {
        Some(given) => Some(given),
        None => front(ctx, &agent.path)?,
    };
    if let Some(kept) = kept {
        MODEL_KEPT.put(ctx, &id, &kept);
    }
    Ok(())
}

/// Whether the conversation runs what the agent's file gives one opened now.
pub(crate) fn as_configured(ctx: &QueryCtx, agent: &Agent, id: u64) -> Result<bool, Error> {
    Ok(MODEL_KEPT.get(ctx, &id)? == front(ctx, &agent.path)?)
}

pub(crate) fn next(ctx: &QueryCtx, id: u64) -> Result<Option<ModelKept>, Error> {
    let Some(kept) = MODEL_KEPT.get(ctx, &id)? else {
        return Ok(None);
    };
    let Some(one) = lasting(ctx, id)? else {
        return Ok(Some(kept));
    };
    let stays = one.closed || crate::sizes::BY_HAND.has(ctx, &id);
    if stays {
        return Ok(Some(kept));
    }
    if !crate::whole_turns::of_provider(ctx, &kept.provider, one.agent)? {
        return Ok(Some(kept));
    }
    let Some(agent) = crate::agents::running(ctx, one.agent)? else {
        return Ok(Some(kept));
    };
    let now = match crate::sizes::given(ctx, &one.place, &agent.path)? {
        Some((_, given)) => Some(given),
        None => front(ctx, &agent.path)?,
    };
    let Some(now) = now.filter(|now| now != &kept) else {
        return Ok(Some(kept));
    };
    match crate::whole_turns::of_provider(ctx, &now.provider, one.agent)? {
        true => Ok(Some(now)),
        false => Ok(Some(kept)),
    }
}

pub(crate) fn configured_for(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    path: &str,
) -> Result<(Configured, Pin, crate::config::ToolContinuation), Error> {
    let (configured, pin, tool_continuation) = configured_file(ctx, path)?;
    let now = of(&configured);
    let next = next(ctx, thread.id)?.or_else(|| now.clone());
    let Some(kept) = next else {
        return Ok((configured, pin, tool_continuation));
    };
    if MODEL_KEPT.get(ctx, &thread.id)?.as_ref() != Some(&kept) {
        MODEL_KEPT.put(ctx, &thread.id, &kept);
    }
    if now.as_ref() == Some(&kept) {
        return Ok((configured, pin, tool_continuation));
    }
    let pin = Pin {
        provider: Some(kept.provider.clone()),
        ..pin
    };
    Ok((laid(ctx, configured, kept)?, pin, tool_continuation))
}

pub(crate) fn laid(
    ctx: &QueryCtx,
    configured: Configured,
    kept: ModelKept,
) -> Result<Configured, Error> {
    let read = configured
        .config()
        .map(|(snapshot, config)| (snapshot, config.clone()));
    let Some((snapshot, config)) = read else {
        return Ok(configured);
    };
    let config = Config {
        model: kept.model,
        max_tokens: kept.max_tokens,
        thinking: kept.thinking,
        compact_at: kept.compact_at,
        ..config
    };
    provided(ctx, snapshot, config, kept.provider)
}

pub(crate) fn thread_card(ctx: &QueryCtx, id: u64) -> Result<Option<AgentSetup>, Error> {
    let Some(one) = lasting(ctx, id)? else {
        return Ok(None);
    };
    let Some(mut setup) = card(ctx, one.agent)? else {
        return Ok(None);
    };
    if let Some(kept) = next(ctx, id)? {
        setup.configured = laid(ctx, setup.configured, kept)?;
    }
    Ok(Some(setup))
}

/// How much fits in a conversation's context: what the agent that keeps it itself says, else what its
/// model's provider does.
pub(crate) fn window(
    ctx: &QueryCtx,
    thread: u64,
    provider: &str,
    model: &str,
) -> Result<Window, Error> {
    match crate::whole_turns::window(ctx, thread)? {
        Some(tokens) => Ok(Window::Tokens(tokens)),
        None => crate::providers::window(ctx, provider, model),
    }
}

pub(crate) fn models(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<ConversationModel>, Error> {
    BY_AGENT.range_of(ctx, &agent, page)?.try_map(|(_, key)| {
        let thread = u64::MAX - key;
        let kept = next(ctx, thread)?;
        let window = match &kept {
            Some(kept) => window(ctx, thread, &kept.provider, &kept.model)?,
            None => Window::Unasked,
        };
        Ok(ConversationModel {
            thread,
            kept,
            window,
        })
    })
}
