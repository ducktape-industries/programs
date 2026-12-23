//! Typed reads. Every forge list is cursored, so one read follows `next`
//! until the program stops offering one and hands the screen a single
//! reply. A typed refusal becomes an `Error`, so
//! the four states of a `Loadable` slot stay honest. A log is the one list
//! read a page at a time ([`log_page`]): a history is as long as the
//! repository is old, and its list shows a screenful.
use std::rc::Rc;
use view::host::{Page, all_pages, malformed};
use view::prelude::*;

use crate::api::Ask as Forge;
use crate::state::{Conversation, Roster, Talk};
use forge_contract::{CommitInfo, PageRequest, PageResponse, Query, Reply};
use identity_contract::Ownership;

pub(crate) const PAGE: PageRequest = PageRequest::every();

/// One read of forge, `next` followed: the pages after the first fold into
/// it. A cursor refused `stale` (an op landed between two pages) starts the
/// read over from its first page ([`all_pages`]). The reply is shared: a
/// screen that lays it out keeps the layout beside it, not a copy of it.
pub(crate) async fn fetch(host: Host, query: Query) -> Result<Rc<Reply>, Error> {
    let pages = all_pages(|after| {
        let ask = match after {
            None => Some(query.clone()),
            Some(after) => with_cursor(&query, after),
        }
        .map(|query| host.ask::<Forge>(query));
        async move {
            let Some(ask) = ask else {
                return Ok((Vec::new(), None));
            };
            let page = ask.await?;
            let next = next_cursor(&page).cloned();
            Ok((vec![page], next))
        }
    })
    .await?;
    pages
        .into_iter()
        .reduce(|mut reply, page| {
            extend(&mut reply, page);
            reply
        })
        .map(Rc::new)
        .ok_or_else(|| malformed("forge answered no page".into()))
}

/// One page of the log `query` asks, as a
/// [`Paged`](view::Paged) reads it: the page after `after`,
/// its commits and the cursor of the one after.
pub(crate) async fn log_page(
    host: Host,
    mut query: Query,
    after: Option<Vec<u8>>,
) -> Result<Page<CommitInfo>, Error> {
    if let Some(page) = query.page_mut() {
        page.after = after;
    }
    match host.ask::<Forge>(query).await? {
        Reply::Log { page, .. } => Ok((page.items, page.next)),
        other => Err(malformed(format!("a log answered {other:?}"))),
    }
}

fn next_cursor(reply: &Reply) -> Option<&Vec<u8>> {
    match reply {
        Reply::LinkPreviews(page) => page.next.as_ref(),
        Reply::LinkStandings(page) => page.next.as_ref(),
        Reply::Repos { page, .. } => page.next.as_ref(),
        Reply::RepoCards { page, .. } => page.next.as_ref(),
        Reply::OwnedRepos { page, .. } => page.next.as_ref(),
        Reply::Refs { page, .. } => page.next.as_ref(),
        Reply::Tree { page, .. } => page.next.as_ref(),
        Reply::Diff { page, .. } => page.next.as_ref(),
        Reply::Changes { page, .. } => page.next.as_ref(),
        Reply::Change { reviews, .. } => reviews.next.as_ref(),
        Reply::Protected { page, .. } => page.next.as_ref(),
        Reply::RefNames { page, .. } => page.next.as_ref(),
        Reply::DiffStat { page, .. } => page.next.as_ref(),
        Reply::Statuses { page, .. } => page.next.as_ref(),
        Reply::ArchivedRepos { page, .. } => page.next.as_ref(),
        Reply::ReviewRequests { page, .. } => page.next.as_ref(),
        Reply::Lines { page, .. } => page.next.as_ref(),
        Reply::StatusRequired { page, .. } => page.next.as_ref(),
        Reply::MergeLine { page, .. } => page.next.as_ref(),
        Reply::Folder { page, .. } => page.next.as_ref(),
        // a log is never read whole: `log_page`
        Reply::Log { .. }
        | Reply::Repo { .. }
        | Reply::Compare { .. }
        | Reply::Blob { .. }
        | Reply::Closure { .. }
        | Reply::Archived { .. }
        | Reply::Shallow { .. }
        | Reply::Compares { .. }
        | Reply::Bounds { .. }
        | Reply::FileLimit { .. }
        | Reply::ReviewRequired { .. }
        | Reply::Entries { .. }
        | Reply::Collection { .. }
        | Reply::Reaches { .. }
        | Reply::Unreached { .. }
        | Reply::Commits { .. }
        | Reply::RefsAfter { .. }
        | Reply::MergeLeft { .. }
        | Reply::RepoCount { .. }
        | Reply::LinkPreview(_)
        | Reply::Link(_)
        | Reply::Review { .. }
        | Reply::Boundaries { .. }
        | Reply::Admits { .. }
        | Reply::Tool { .. }
        | Reply::Discussable(_)
        | Reply::Label(_)
        | Reply::Conversation(_)
        | Reply::Words(_) => None,
    }
}

/// The same question, continued. An unpaged query has no continuation.
fn with_cursor(query: &Query, after: Vec<u8>) -> Option<Query> {
    let mut query = query.clone();
    query.page_mut()?.after = Some(after);
    Some(query)
}

fn absorb<T>(page: &mut PageResponse<T>, more: PageResponse<T>) {
    page.items.extend(more.items);
    page.next = more.next;
}

fn extend(into: &mut Reply, more: Reply) {
    match (into, more) {
        (Reply::LinkPreviews(page), Reply::LinkPreviews(more)) => absorb(page, more),
        (Reply::LinkStandings(page), Reply::LinkStandings(more)) => absorb(page, more),
        (Reply::Repos { page, .. }, Reply::Repos { page: more, .. }) => absorb(page, more),
        (Reply::RepoCards { page, .. }, Reply::RepoCards { page: more, .. }) => absorb(page, more),
        (Reply::OwnedRepos { page, .. }, Reply::OwnedRepos { page: more, .. }) => {
            absorb(page, more)
        }
        (Reply::Refs { page, .. }, Reply::Refs { page: more, .. }) => absorb(page, more),
        (Reply::Tree { page, .. }, Reply::Tree { page: more, .. }) => absorb(page, more),
        (Reply::Diff { page, .. }, Reply::Diff { page: more, .. }) => {
            forge_contract::join_diff_pages(&mut page.items, more.items);
            page.next = more.next;
        }
        (Reply::Changes { page, .. }, Reply::Changes { page: more, .. }) => absorb(page, more),
        (Reply::Change { reviews, .. }, Reply::Change { reviews: more, .. }) => {
            absorb(reviews, more)
        }
        (Reply::Statuses { page, .. }, Reply::Statuses { page: more, .. }) => absorb(page, more),
        (Reply::StatusRequired { page, .. }, Reply::StatusRequired { page: more, .. }) => {
            absorb(page, more)
        }
        (Reply::ReviewRequests { page, .. }, Reply::ReviewRequests { page: more, .. }) => {
            absorb(page, more)
        }
        (Reply::MergeLine { page, .. }, Reply::MergeLine { page: more, .. }) => absorb(page, more),
        _ => {}
    }
}

pub(crate) async fn writers(host: Host, repo: String) -> Result<Option<Ownership>, Error> {
    let policy = host
        .query(ownership_contract::ask::Effective {
            program: forge_contract::PROGRAM.to_owned(),
            key: forge_contract::owned_repo_key(&repo),
        })
        .await?;
    let by_policy = policy.map(|policy| policy_view::link::list(&policy.write));
    let key = forge_contract::repo_key(&repo);
    let by_access = policy_view::link::access_writers(&host, forge_contract::PROGRAM, &key).await?;
    Ok(match (by_policy, by_access) {
        (Some(policy), Some(access)) => Some(policy_view::link::narrower(policy, access)),
        (policy, access) => policy.or(access),
    })
}

pub(crate) async fn conversation(
    host: Host,
    talk: Talk,
    viewer: Vec<forge_contract::Principal>,
) -> Result<Conversation, Error> {
    let at = change_conversation(&talk);
    let roots = move |ask| host.query(ask);
    let (rows, _) =
        conversations_contract::view::roots(roots, at.clone(), viewer, None, usize::MAX, u64::MAX)
            .await?;
    Ok(Conversation { at, rows })
}

pub(crate) fn change_conversation(talk: &Talk) -> conversations_contract::Address {
    let resource = forge_contract::change_conversation(forge_contract::PROGRAM, &talk.repo, talk.n);
    conversations_contract::Address::of(resource)
}

/// Every account identity lists, and what each is called.
pub(crate) async fn roster(host: Host) -> Result<Roster, Error> {
    let accounts = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let named = conversations_contract::view::named(accounts.clone(), |ask| host.query(ask));
    let names = named.await?;
    Ok(Roster { accounts, names })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_pages_keep_labels_and_follow_the_destination_cursor() {
        let path = vec!["project".into(), "1".into()];
        let mut first = Reply::LinkPreviews(PageResponse {
            height: 1,
            items: vec![(path.clone(), None)],
            next: Some(vec![1]),
        });
        assert_eq!(next_cursor(&first), Some(&vec![1]));
        extend(
            &mut first,
            Reply::LinkPreviews(PageResponse {
                height: 2,
                items: vec![(path, Some("project #1".into()))],
                next: None,
            }),
        );
        let Reply::LinkPreviews(page) = first else {
            panic!("preview reply");
        };
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[1].1.as_deref(), Some("project #1"));
        assert_eq!(page.next, None);
    }
}
