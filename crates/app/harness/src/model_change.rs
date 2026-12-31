//! A conversation changes its model only when the destination has answered on its existing history. A change somebody
//! asks for waits for an account of the destination. One harness starts itself, as the work's size is said otherwise
//! (`sizes`), begins only where the destination answers now, and is else kept as failed while the conversation goes on.
use crate::agents::{Agent, thread};
use crate::gate::Act;
use crate::model_program;
use crate::state::{MODEL_KEPT, THREADS};
use crate::{
    Body, Configured, Context, HarnessNotice, ModelChange, ModelChangeState, ModelKept, Op,
    ThreadRow,
};
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, wrong_state};
use harness_provider_trait::Answering;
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

pub(crate) fn chosen_by_its_sender(ctx: &Ctx, id: u64) -> Result<ThreadRow, Error> {
    let row = thread(ctx, id)?;
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, Some(row.manager), Act::Run)?;
    }
    match row.closed {
        true => Err(wrong_state("a closed conversation cannot change model")),
        false => Ok(row),
    }
}

pub(crate) fn request(
    ctx: &Ctx,
    id: u64,
    expected: ModelKept,
    destination: ModelKept,
    compact: bool,
) -> Result<(), Error> {
    let mut row = chosen_by_its_sender(ctx, id)?;
    if row.paused() {
        return Err(wrong_state(
            "resolve the unfinished provider-hosted continuation before changing model",
        ));
    }
    let current = crate::kept::next(ctx, id)?;
    if let Some(model) = &current {
        MODEL_KEPT.put(ctx, &id, model);
    }
    crate::sizes::chosen(ctx, id);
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
    let asks_nobody = begins(ctx, &row, &expected, &destination, compact)?;
    let change = ModelChange {
        expected,
        destination,
        requested_by: ctx.sender()?,
        requested_at: ctx.env().height,
        compact,
        state: ModelChangeState::Pending,
    };
    begin(ctx, &mut row, change, asks_nobody)?;
    THREADS.put(ctx, &id, &row);
    if !asks_nobody {
        let next = Op::Resume { thread: id };
        ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    }
    Ok(())
}

fn answering(ctx: &QueryCtx, row: &ThreadRow, destination: &ModelKept) -> Result<Answering, Error> {
    let talk = crate::whole_turns::talk(ctx, row)?;
    let (agent, talk) = (Some(row.agent), Some(talk));
    model_program::answering(ctx, &destination.provider, None, agent, talk)
}

fn waits_for_nobody(ctx: &QueryCtx, row: &ThreadRow, destination: &ModelKept) -> Result<(), Error> {
    let why = match answering(ctx, row, destination)? {
        Answering::Now(_) | Answering::Refused(_) | Answering::Never => return Ok(()),
        Answering::Later => "a request waits until one of its accounts can take it".to_owned(),
        Answering::Held(why) => why,
    };
    let provider = &destination.provider;
    Err(wrong_state(model_program::no_answer_now(
        ctx, provider, &why,
    )))
}

fn begins(
    ctx: &QueryCtx,
    row: &ThreadRow,
    expected: &ModelKept,
    destination: &ModelKept,
    compact: bool,
) -> Result<bool, Error> {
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
    match answering(ctx, row, destination)? {
        Answering::Now(_) | Answering::Later | Answering::Held(_) => {}
        Answering::Refused(why) => {
            let provider = &destination.provider;
            return Err(wrong_state(model_program::no_answer_now(
                ctx, provider, &why,
            )));
        }
        Answering::Never => {
            return Err(wrong_state(format!(
                "{}: a destination names one of the words that model's Accounts lists, or a program that takes turns",
                model_program::unknown(&destination.provider)
            )));
        }
    }
    let kept_elsewhere = keeps_its_talk(ctx, row.agent, expected, destination, compact)?;
    let (from, to) = by_their_words(ctx, expected, destination)?;
    let differs_in_spelling = !compact && from == to;
    Ok(kept_elsewhere || differs_in_spelling)
}

fn begin(
    ctx: &ExecCtx,
    row: &mut ThreadRow,
    change: ModelChange,
    asks_nobody: bool,
) -> Result<(), Error> {
    let id = row.id;
    let (from, to) = by_their_words(ctx, &change.expected, &change.destination)?;
    if asks_nobody {
        MODEL_KEPT.put(ctx, &id, &change.destination);
        let state = ModelChangeState::Applied { frame: row.frames };
        CHANGES.put(ctx, &id, &ModelChange { state, ..change });
        let changes = crate::wire::notice::model_changes(&from, &to);
        let text = format!("Model change applied: {changes}");
        return crate::turns::append(ctx, row, Body::Notice { text });
    }
    CHANGES.put(ctx, &id, &change);
    crate::state::MODEL_FAILURES.remove(ctx, &id);
    crate::state::RETRIES.remove(ctx, &id);
    crate::idle_compaction::ended(ctx, id);
    crate::routes::released(ctx, id);
    let notice = HarnessNotice::ModelChange { from, to };
    crate::turns::say(ctx, row, Body::Harness { notice })
}

pub(crate) fn sized(
    ctx: &ExecCtx,
    row: &mut ThreadRow,
    expected: ModelKept,
    destination: ModelKept,
) -> Result<bool, Error> {
    if expected == destination {
        return Ok(true);
    }
    let is_longer = matches!(
        (row.context, destination.compact_at),
        (Context::Measured(tokens), Some(at)) if tokens >= at
    );
    let keeps_its_own = crate::whole_turns::of_provider(ctx, &destination.provider, row.agent)?;
    let compact = is_longer && !keeps_its_own;
    let begins = waits_for_nobody(ctx, row, &destination)
        .and_then(|()| begins(ctx, row, &expected, &destination, compact));
    let change = ModelChange {
        expected,
        destination,
        requested_by: Principal::Account(row.agent),
        requested_at: ctx.env().height,
        compact,
        state: ModelChangeState::Pending,
    };
    match begins {
        Ok(asks_nobody) => begin(ctx, row, change, asks_nobody).map(|()| true),
        Err(refused) => {
            let reason = refused.message;
            let state = ModelChangeState::Failed { reason };
            let says_so_already = read(ctx, row.id)?
                .is_some_and(|told| told.state == state && told.destination == change.destination);
            if !says_so_already {
                CHANGES.put(ctx, &row.id, &ModelChange { state, ..change });
            }
            Ok(false)
        }
    }
}

/// A change as it is told: by the word of each provider, which is one whichever way settings name it.
fn by_their_words(
    ctx: &QueryCtx,
    from: &ModelKept,
    to: &ModelKept,
) -> Result<(ModelKept, ModelKept), Error> {
    let by_its_word = |kept: &ModelKept| {
        let provider = model_program::word(ctx, &kept.provider)?;
        Ok::<_, Error>(ModelKept {
            provider,
            ..kept.clone()
        })
    };
    Ok((by_its_word(from)?, by_its_word(to)?))
}

/// Whether the program that does the conversation's turns whole (whole_turns.rs) keeps what was said
/// for the destination too, so nothing of it has to be asked first. What such a program keeps cannot
/// be handed to a model that is told the whole conversation, nor the other way round, nor summarized.
fn keeps_its_talk(
    ctx: &QueryCtx,
    agent: ::program::AccountNumber,
    from: &ModelKept,
    to: &ModelKept,
    compact: bool,
) -> Result<bool, Error> {
    let is_whole = |kept: &ModelKept| crate::whole_turns::of_provider(ctx, &kept.provider, agent);
    match (is_whole(from)?, is_whole(to)?) {
        (false, false) => Ok(false),
        (true, true) if compact => Err(wrong_state(format!(
            "{} keeps this conversation itself, so harness has nothing of it to summarize",
            model_program::called(ctx, &from.provider)
        ))),
        (true, true) => Ok(true),
        (true, false) | (false, true) => Err(wrong_state(format!(
            "{} and {} keep a conversation in two different places, so this one cannot go on with the other: renew it, and the new one starts on the model its agent's settings name",
            model_program::called(ctx, &from.provider),
            model_program::called(ctx, &to.provider)
        ))),
    }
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
    crate::sizes::follow(ctx, row, agent)?;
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
    word: &str,
    model: &str,
) -> Result<(), Error> {
    let Some(mut change) =
        read(ctx, row.id)?.filter(|change| change.state == ModelChangeState::Prepared)
    else {
        return Ok(());
    };
    let wanted = model_program::word(ctx, &change.destination.provider)?;
    let destination = wanted == word && change.destination.model == model;
    if !destination {
        let reason = format!(
            "destination {wanted}/{} was requested but {word}/{model} answered",
            change.destination.model
        );
        change.state = ModelChangeState::Failed { reason };
        CHANGES.put(ctx, &row.id, &change);
        return Ok(());
    }
    let (from, to) = by_their_words(ctx, &change.expected, &change.destination)?;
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
                crate::wire::notice::model_changes(&from, &to),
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
