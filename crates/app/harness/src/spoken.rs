//! What an agent's manager has it say: words written beforehand, posted as the agent with no model
//! asked. No conversation of the agent wrote them, so the one that is answered hears them then
//! (`posted::unwritten`).
use ::program::{AccountNumber, Error, ExecCtx, invalid};
use messaging_trait::{Address, Post, Said};

use crate::agents::agent_named;
use crate::gate::{Act, sent_by_agent, stewarded};

pub(crate) fn speak_for(
    ctx: &ExecCtx,
    number: AccountNumber,
    at: Address,
    id: &str,
    text: String,
) -> Result<(), Error> {
    agent_named(ctx, number)?;
    if !sent_by_agent(ctx, number) {
        stewarded(ctx, number, None, Act::SpeakAsTheAgent)?;
    }
    if text.trim().is_empty() {
        return Err(invalid("what an agent is to say carries text"));
    }
    let post = Post {
        at: crate::place_names::now_at(ctx, &at)?,
        message_id: format!("said-for-{number}-{id}"),
        said: Said::typed(&text),
        author: None,
    };
    messaging_trait::say_as(ctx, number, post)
}
