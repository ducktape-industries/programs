//! The labels of harness's own links: an agent (`<agent>`, `create/<agent>`, `<agent>/<tab>`) reads
//! as its account's name, and an agent's conversation, at a place or by its number, as its topic,
//! else its title.
use ::program::{Error, QueryCtx};
use identity_contract::face_of;
use store::labels::{Labels, LinkPreviews};

use crate::ThreadRow;
use crate::queries::thread_at;
use crate::sight::Sight;

pub(crate) fn link_previews(
    ctx: &QueryCtx,
    sight: &Sight,
    ask: LinkPreviews,
) -> Result<Labels, Error> {
    store::labels::answer(ctx, ask, |path| label(ctx, sight, path))
}

fn label(ctx: &QueryCtx, sight: &Sight, path: &[String]) -> Result<Option<String>, Error> {
    if let Some((agent, conversation)) = crate::conversation_of(path) {
        let thread = crate::state::THREADS.get(ctx, &conversation)?;
        let its_own = thread.filter(|thread| thread.agent == agent);
        return titled(ctx, sight, agent, its_own);
    }
    let (agent, place) = match path {
        [create, agent] if create == "create" => (agent, &[][..]),
        [agent, place @ ..] => (agent, place),
        [] => return Ok(None),
    };
    let Ok(agent) = agent.parse() else {
        return Ok(None);
    };
    let thread = match place.is_empty() {
        true => None,
        false => thread_at(ctx, agent, place.join("/"))?,
    };
    titled(ctx, sight, agent, thread)
}

fn titled(
    ctx: &QueryCtx,
    sight: &Sight,
    agent: u64,
    thread: Option<ThreadRow>,
) -> Result<Option<String>, Error> {
    if let Some(thread) = thread {
        let titled = sight
            .topic(thread.id)?
            .filter(|topic| !topic.trim().is_empty())
            .unwrap_or(thread.title);
        if !titled.trim().is_empty() {
            return Ok(Some(titled));
        }
    }
    Ok(face_of(ctx, agent)?.map(|face| face.called()))
}
