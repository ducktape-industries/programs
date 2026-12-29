//! What links_found answers: repositories by their names, then changes by their numbers and titles, the
//! newest first, out of an index of those words kept as a write names either.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use store::found::{FoundBy, FoundLink};
use words::{Budget, Index};

use crate::state::{
    ARCHIVED, CALLED, CALLED_WHOLE, CHANGES, Called, REPOS, load_change, repo_exists, storage,
};
use crate::{Change, ChangeState, Named, PageRequest, PageResponse, change_path};

const NAMES_A_PAGE: u64 = 50;
const NAMES: Index<Called> = Index::new(CALLED, &[]);

pub(crate) fn repository_named(ctx: &ExecCtx, repo: &str) {
    NAMES.keep(ctx, &(0, repo.to_owned(), 0), None, repo);
}

fn called(change: &Change) -> String {
    format!("{} {}", change.n, change.title)
}

pub(crate) fn change_named(ctx: &ExecCtx, repo: &str, was: Option<&Change>, change: &Change) {
    let newest_first = u64::MAX - change.created_height;
    let at = (newest_first, repo.to_owned(), change.n);
    let was = was.map(called);
    NAMES.keep(ctx, &at, was.as_deref(), &called(change));
}

pub(crate) fn name_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let (of_changes, after): (bool, Option<Vec<u8>>) = moves::cursor(after)?.unwrap_or_default();
    let next = match of_changes {
        false => {
            let named = REPOS.batch(ctx, after.as_deref(), NAMES_A_PAGE)?;
            for (repo, _) in &named.rows {
                repository_named(ctx, repo);
            }
            named.next
        }
        true => {
            let named = CHANGES.batch(ctx, after.as_deref(), NAMES_A_PAGE)?;
            for ((repo, _), change) in &named.rows {
                change_named(ctx, repo, None, change);
            }
            named.next
        }
    };
    let after = match (of_changes, next) {
        (_, Some(next)) => (of_changes, Some(next)),
        (false, None) => (true, None),
        (true, None) => {
            CALLED_WHOLE.begun(ctx);
            return Ok(None);
        }
    };
    Ok(Some(abi::encode(&after)))
}

fn stands(state: ChangeState) -> &'static str {
    match state {
        ChangeState::Open => "Open",
        ChangeState::Closed => "Closed",
        ChangeState::Merged => "Merged",
    }
}

// A link of what stands at a place, and what it is called there.
fn found(ctx: &QueryCtx, (_, repo, n): &Called) -> Result<(FoundLink, String), Error> {
    let link = |path: Vec<String>, name: String, beside: String| -> Result<FoundLink, Error> {
        let steps: Vec<&str> = path.iter().map(String::as_str).collect();
        let address = ducklink::path(&ctx.env().program, &steps)
            .ok_or_else(|| storage(format!("{name} has no link")))?;
        Ok(FoundLink {
            address,
            name,
            beside,
            by: FoundBy::Name,
        })
    };
    let is_a_repository = *n == 0;
    if is_a_repository {
        if !repo_exists(ctx, repo) {
            return Err(storage(format!("{repo} is indexed but is no repository")));
        }
        let beside = match ARCHIVED.has(ctx, repo) {
            true => "Repository · Archived",
            false => "Repository",
        };
        let link = link(
            Named::Repository.path(repo),
            repo.clone(),
            beside.to_owned(),
        )?;
        return Ok((link, repo.clone()));
    }
    let change = load_change(ctx, repo, *n)?;
    let name = format!("#{n} · {}", change.title);
    let beside = format!("Change in {repo} · {}", stands(change.state));
    let link = link(change_path(repo, *n), name, beside)?;
    Ok((link, called(&change)))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let is_whole = CALLED_WHOLE.whole(ctx)?;
    if !is_whole {
        return Err(wrong_state(
            "the repositories and changes from before this version are still being read: ask again \
             once they are, a few blocks after it landed",
        ));
    }
    let terms = words::search_terms(typed);
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &terms)))?;
    let budget = &mut Budget::of_a_page();
    NAMES.found(ctx, &wanted, &listing, budget, |at| found(ctx, at))
}
