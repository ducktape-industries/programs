//! The labels of harness's own links: an agent (`<agent>`, `create/<agent>`, `<agent>/<tab>`) reads
//! as its account's name, and an agent's conversation at a place as its topic, else its title.
use ::program::{Error, QueryCtx};
use store::labels::{Labels, LinkPreviews};

use crate::agents::profile;
use crate::queries::{thread_at, topic};

pub(crate) fn link_previews(ctx: &QueryCtx, ask: LinkPreviews) -> Result<Labels, Error> {
    store::labels::answer(ctx, ask, |path| label(ctx, path))
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let (agent, place) = match path {
        [create, agent] if create == "create" => (agent, &[][..]),
        [agent, place @ ..] => (agent, place),
        [] => return Ok(None),
    };
    let Ok(agent) = agent.parse() else {
        return Ok(None);
    };
    if !place.is_empty()
        && let Some(thread) = thread_at(ctx, agent, place.join("/"))?
    {
        let titled = topic(ctx, thread.id)?
            .filter(|topic| !topic.trim().is_empty())
            .unwrap_or(thread.title);
        if !titled.trim().is_empty() {
            return Ok(Some(titled));
        }
    }
    Ok(profile(ctx, agent)?.map(|profile| profile.name))
}
