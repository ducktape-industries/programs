//! A reply the model cut short at its output limit. The conversation goes on once, with whatever
//! else came while it was answering. A second cut leaves a failure, not a second continuation.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::state::MODEL_KEPT;
use crate::turns::{give_up, goes_with_the_request};
use crate::whole_turns::ASKED_ON;
use crate::{Body, Stop, ThreadRow, light, resume, wire};

const HEADER: &str = "harness max_tokens:";

pub(crate) fn is_notice(ctx: &QueryCtx, body: &Body) -> Result<bool, Error> {
    let Body::Post { author, text } = body else {
        return Ok(false);
    };
    Ok(text.starts_with(HEADER) && *author == resume::own_account(ctx)?)
}

pub(crate) struct Cut {
    output: u64,
    twice: bool,
    had_answered: bool,
}

impl Cut {
    pub(crate) fn of(
        ctx: &ExecCtx,
        thread: &ThreadRow,
        reply: &wire::Reply,
    ) -> Result<Self, Error> {
        let twice = thread.last_stop == Some(Stop::MaxTokens) && ASKED_ON.has(ctx, &thread.id);
        let had_answered = light::cut_off(ctx, thread, &reply.said, !twice)?;
        Ok(Self {
            output: reply.usage.output,
            twice,
            had_answered,
        })
    }

    pub(crate) fn settled(self, ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
        let output = self.output;
        let limit = match MODEL_KEPT.get(ctx, &thread.id)? {
            Some(kept) => format!("{} tokens; {output} reported", kept.max_tokens),
            None => format!("{output} output tokens reported"),
        };
        let author = resume::own_account(ctx)?;
        let text = format!(
            "{HEADER} your answer was cut off at the output limit ({limit}). What you had not written or called is lost. Calls already made stand. No unfinished text was posted automatically."
        );
        if !self.twice {
            ASKED_ON.put(ctx, &thread.id, &self.had_answered);
            let text = format!(
                "{text} Continue in smaller pieces. Give any automatic reply in full, not just its tail."
            );
            return goes_with_the_request(ctx, thread, Body::Post { author, text });
        }
        let more = thread.due() || thread.held > 0;
        let reason = format!("the model reached max_tokens twice in a row ({limit})");
        let text =
            format!("{text} This happened twice in a row. Harness stopped asking you to continue.");
        goes_with_the_request(ctx, thread, Body::Post { author, text })?;
        if more {
            return crate::usage::model_failed(ctx, thread, &reason);
        }
        give_up(ctx, thread, reason)
    }
}
