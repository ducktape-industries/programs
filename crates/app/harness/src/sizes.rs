//! The model a conversation works with by the size its work's own program says (`store::sizes`) and what the agent's
//! settings file has for that size: asked as it opens and whenever it has something to answer, acted on as it changed.
//! A model somebody chose for the conversation (`ChangeModel`) stays, until they leave it to the size (`FollowSize`).
use ::program::{Ctx, Error, ExecCtx, QueryCtx};
use store::sizes::Size;
use store::{Map, Set};

use crate::agents::Agent;
use crate::config::ForSize;
use crate::state::MODEL_KEPT;
use crate::{ModelChangeState, ModelKept, Place, ThreadRow};

pub(crate) const SIZED: Map<u64, Size> = Map::new("sized/");
pub(crate) const BY_HAND: Set<u64> = Set::new("model-by-hand/");

fn said(ctx: &QueryCtx, place: &str) -> Option<Size> {
    let Some(Place::Resource { resource, .. }) = Place::of_key(place) else {
        return None;
    };
    let program = crate::place_names::program_now(ctx, &resource.program).ok()?;
    let path = resource.id.split('/').map(str::to_owned).collect();
    store::sizes::asked(ctx, &program, path).ok()?
}

fn laid(front: ModelKept, of: &ForSize) -> ModelKept {
    let of = of.clone();
    ModelKept {
        model: of.model.unwrap_or(front.model),
        provider: of.provider.unwrap_or(front.provider),
        max_tokens: of.max_tokens.unwrap_or(front.max_tokens),
        thinking: of.thinking.or(front.thinking),
        compact_at: of.compact_at.or(front.compact_at),
        service: front.service,
    }
}

pub(crate) fn given(
    ctx: &QueryCtx,
    place: &str,
    path: &str,
) -> Result<Option<(Size, ModelKept)>, Error> {
    let sizes = crate::agents::sizes(ctx, path);
    if sizes.is_empty() {
        return Ok(None);
    }
    let (Some(size), Some(front)) = (said(ctx, place), crate::kept::front(ctx, path)?) else {
        return Ok(None);
    };
    let given = match sizes.of(size) {
        Some(of) => laid(front, of),
        None => front,
    };
    Ok(Some((size, given)))
}

pub(crate) fn opened(
    ctx: &ExecCtx,
    agent: &Agent,
    id: u64,
    place: &str,
) -> Result<Option<ModelKept>, Error> {
    let given = given(ctx, place, &agent.path)?;
    Ok(given.map(|(size, given)| {
        SIZED.put(ctx, &id, &size);
        given
    }))
}

pub(crate) fn chosen(ctx: &ExecCtx, id: u64) {
    BY_HAND.insert(ctx, &id);
}

pub(crate) fn left_to_size(ctx: &Ctx, id: u64) -> Result<(), Error> {
    crate::model_change::chosen_by_its_sender(ctx, id)?;
    if BY_HAND.has(ctx, &id) {
        BY_HAND.remove(ctx, &id);
        SIZED.remove(ctx, &id);
    }
    Ok(())
}

pub(crate) fn follow(ctx: &ExecCtx, row: &mut ThreadRow, agent: &Agent) -> Result<(), Error> {
    let is_changing = row.paused() || crate::model_change::active(ctx, row.id)?;
    let stays = !row.due() || is_changing || BY_HAND.has(ctx, &row.id);
    if stays {
        return Ok(());
    }
    let Some((size, given)) = given(ctx, &row.place, &agent.path)? else {
        return Ok(());
    };
    if SIZED.get(ctx, &row.id)? == Some(size) {
        return Ok(());
    }
    let Some(now) = MODEL_KEPT.get(ctx, &row.id)? else {
        return Ok(());
    };
    let has_begun_or_needs_none = crate::model_change::sized(ctx, row, now, given)?;
    if has_begun_or_needs_none {
        SIZED.put(ctx, &row.id, &size);
    }
    Ok(())
}

pub(crate) fn chosen_before_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let changes = crate::model_change::CHANGES.batch(ctx, after.as_deref(), limit)?;
    for (id, change) in changes.rows {
        let is_harness_own = SIZED.has(ctx, &id);
        let has_failed = matches!(change.state, ModelChangeState::Failed { .. });
        let was_chosen = !is_harness_own && !has_failed;
        if was_chosen {
            chosen(ctx, id);
        }
    }
    Ok(changes.next)
}
