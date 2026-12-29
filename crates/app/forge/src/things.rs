//! What a list says of forge: the change a link leads into, or the repository where it leads to
//! anything else there.
use ::program::{Error, QueryCtx};
use store::things::Thing;

use crate::Named;
use crate::state::{CHANGES, REPOS};

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some((repo, named)) = Named::read(path) else {
        return Ok(Some(Thing::default()));
    };
    if let Named::Change { n } | Named::Message { n, .. } = named {
        let change = CHANGES.get(ctx, &(repo.clone(), n))?;
        return Ok(change.map(|change| {
            let title = crate::change_title(&repo, n, &change.title);
            Thing::named(crate::change_path(&repo, n), title).found()
        }));
    }
    let known = REPOS.has(ctx, &repo);
    let named = || Thing::named(Named::Repository.path(&repo), repo.as_str()).found();
    Ok(known.then(named))
}
