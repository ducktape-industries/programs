//! What is known of an op before it is sent. One that would leave an agent answering nobody, on a
//! model its provider does not list or on settings that do not read, is refused to the agent that
//! writes it, sent or put before someone to sign: it would show only once a person had signed it.
use ::program::within::filled_by;
use ::program::{Error, ProgramId, QueryCtx, invalid};
use identity_role::{Change, Op as Identity, Script};

use crate::Op;
use crate::config::PromptConfig;
use crate::tools::{Reads, Run};

pub(crate) const NO_PROVIDER: &str = "names no provider, and an agent run from it answers nobody: above its closing +++ goes a line such as provider = \"ducktape-industries/model-adapter-anthropic\"";

/// `sent` as it stands, or once the settings its op starts an agent on are found to read.
pub(crate) fn checked(
    ctx: &QueryCtx,
    program: &str,
    payload: &[u8],
    sent: Run,
) -> Result<Run, Error> {
    let mut starts_on = Vec::new();
    for (program, payload) in ops_of(ctx, program, payload)? {
        if *program == *ctx.env().program {
            on_a_listed_model(ctx, &payload)?;
        } else if **ctx.env().role(abi::role::IDENTITY)? == *program {
            starts_on.extend(settings_it_starts_on(ctx, &payload));
        }
    }
    if starts_on.is_empty() {
        return Ok(sent);
    }
    let files = starts_on.iter().map(|path| (path.clone(), None)).collect();
    let then: Reads = Box::new(move |_, read| {
        for (path, (_, file)) in starts_on.iter().zip(read) {
            let settings = PromptConfig::parse(&file).map_err(|malformed| {
                invalid(format!(
                    "{path} does not read as an agent's settings, and an agent run from it answers nobody: {malformed}. Nothing was sent: write that file as harness's guide shows under ## Make an agent, then send this again"
                ))
            })?;
            if settings.pin.provider.is_none() {
                return Err(invalid(format!(
                    "{path} {NO_PROVIDER}. Nothing was sent: write that line, then send this again"
                )));
            }
        }
        Ok(sent)
    });
    Ok(Run::Files { files, then })
}

// the op itself, or those it asks someone to sign
fn ops_of(
    ctx: &QueryCtx,
    program: &str,
    payload: &[u8],
) -> Result<Vec<(ProgramId, Vec<u8>)>, Error> {
    let asks = filled_by::<approvals_trait::Op>(ctx).is_some_and(|asks| asks == program);
    match asks {
        true => crate::tools::deeds::asks_to_sign(ctx, program, payload),
        false => Ok(vec![(program.into(), payload.to_vec())]),
    }
}

fn on_a_listed_model(ctx: &QueryCtx, payload: &[u8]) -> Result<(), Error> {
    let Ok(Op::ChangeModel { destination, .. }) = abi::decode(payload) else {
        return Ok(());
    };
    let said = crate::models::unlisted(ctx, &destination.provider, &destination.model);
    said.map_or(Ok(()), |said| {
        Err(invalid(format!(
            "{said}. Nothing was sent: name one of those, or send ListModels first, which reads that list anew"
        )))
    })
}

// a file not written yet is no reason to refuse: it may come after the script
fn settings_it_starts_on(ctx: &QueryCtx, payload: &[u8]) -> Option<String> {
    let changes = match abi::decode(payload).ok()? {
        Identity::SetAccount { changes, .. } | Identity::MakeAgent { changes, .. } => changes,
        _ => return None,
    };
    let Script { calls, config } = changes.into_iter().find_map(|change| match change {
        Change::Script(script) => script,
        _ => None,
    })?;
    let stands = || files_trait::file_at(ctx, &config, None);
    let runs_here = *calls == *ctx.env().program && stands().ok()?.is_some();
    runs_here.then_some(config)
}
