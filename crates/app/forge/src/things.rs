//! What a list says of forge: the change a link leads into, or the repository where it leads to
//! anything else there.
use ::program::{Error, QueryCtx};
use store::things::Thing;

use crate::state::{CHANGES, REPOS};

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let said_on_one = || crate::change_message_link(path).map(|(repo, n, _)| (repo, n));
    if let Some((repo, n)) = crate::change_link(path).or_else(said_on_one) {
        let change = CHANGES.get(ctx, &(repo.clone(), n))?;
        return Ok(change.map(|change| {
            let title = crate::change_title(&repo, n, &change.title);
            Thing::named(crate::change_path(&repo, n), title)
        }));
    }
    let Some((repo, _)) = crate::repo_in(path) else {
        return Ok(Some(Thing::default()));
    };
    let known = REPOS.has(ctx, &repo);
    let own_path = crate::repo_segments(&repo).into_iter().map(str::to_owned);
    Ok(known.then(|| Thing::named(own_path.collect(), repo.as_str())))
}
