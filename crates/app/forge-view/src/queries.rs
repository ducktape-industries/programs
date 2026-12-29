//! Typed reads. Most of forge's lists are read whole: one read follows `next` until the program
//! stops offering one and hands the screen a single reply. A diff lands with its first page, and
//! the rest is read behind it ([`rest`]). A list that grows with a repository or the network (its
//! history, its refs, its changes, the repositories, a change's conversation) is read a page at a
//! time as it is scrolled ([`page`]). A typed refusal becomes an `Error`, so the four states of a
//! `Loadable` slot stay honest.
use std::rc::Rc;
use view::host::{Page, all_pages, malformed};
use view::prelude::*;

use crate::api::Ask as Forge;
use crate::state::Talk;
use forge_contract::{PageRequest, PageResponse, Query, Reply};
use ownership_contract::Writers;

pub(crate) const PAGE: PageRequest = PageRequest::every();
/// A page of the repositories, which are all drawn, or of history, whose commits carry their whole
/// messages: forge's largest page of them is more than a screen waits for.
pub(crate) const SCREEN: PageRequest = PageRequest::first(50);
const LINES: u64 = 50;

/// One read of forge: a diff's first page, or every page of anything else.
pub(crate) async fn fetch(host: Host, query: Query) -> Result<Rc<Reply>, Error> {
    match query {
        Query::Diff { .. } => host.ask::<Forge>(query).await.map(Rc::new),
        _ => followed(host, query, None).await,
    }
}

/// `first` with every page after it.
pub(crate) async fn rest(host: Host, query: Query, first: Rc<Reply>) -> Result<Rc<Reply>, Error> {
    followed(host, query, Some(first)).await
}

/// `next` followed from `first`, or from the page asked where none is at hand: the pages after it
/// fold into it. A cursor refused `stale` starts the read over from its first page ([`all_pages`]),
/// which is then asked. The reply is shared: a screen that lays it out keeps the layout beside it,
/// not a copy of it.
async fn followed(
    host: Host,
    query: Query,
    mut first: Option<Rc<Reply>>,
) -> Result<Rc<Reply>, Error> {
    let pages = all_pages(|after| {
        let held = first.take();
        let ask = match after {
            None => Some(query.clone()),
            Some(after) => with_cursor(&query, after),
        }
        .filter(|_| held.is_none())
        .map(|query| host.ask::<Forge>(query));
        async move {
            let page = match (held, ask) {
                (Some(held), _) => (*held).clone(),
                (None, Some(ask)) => ask.await?,
                (None, None) => return Ok((Vec::new(), None)),
            };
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
        .ok_or_else(|| malformed(say!(forge_answered_no_page).into()))
}

pub(crate) fn goes_on(reply: &Reply) -> bool {
    next_cursor(reply).is_some()
}

pub(crate) async fn page<T>(
    host: Host,
    mut query: Query,
    after: Option<Vec<u8>>,
    rows: fn(Reply) -> Option<Page<T>>,
) -> Result<Page<T>, Error> {
    if let Some(page) = query.page_mut() {
        page.after = after;
    }
    let reply = host.ask::<Forge>(query).await?;
    rows(reply).ok_or_else(|| malformed(say!(forge_answered_another_listing).into()))
}

fn next_cursor(reply: &Reply) -> Option<&Vec<u8>> {
    match reply {
        Reply::LinkPreviews(page) => page.next.as_ref(),
        Reply::LinkStandings(page) => page.next.as_ref(),
        Reply::LinkEnds(page) => page.next.as_ref(),
        Reply::LinkThings(page) => page.next.as_ref(),
        Reply::Repos { page, .. } => page.next.as_ref(),
        Reply::OwnedRepos { page, .. } => page.next.as_ref(),
        Reply::Tree { page, .. } => page.next.as_ref(),
        Reply::Diff { page, .. } => page.next.as_ref(),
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
        Reply::Log { .. }
        | Reply::RepoCards { .. }
        | Reply::ChangesListed(_)
        | Reply::RefsUnder(_)
        | Reply::Refs { .. }
        | Reply::Changes { .. }
        | Reply::RepoCard(_)
        | Reply::RefsNamed(_)
        | Reply::MergeStanding(_)
        | Reply::MergeAskedAt(_)
        | Reply::Access { .. }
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
        | Reply::Reaches { .. }
        | Reply::Unreached { .. }
        | Reply::Commits { .. }
        | Reply::RefsAfter { .. }
        | Reply::MergeLeft { .. }
        | Reply::MergeTested { .. }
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
        | Reply::LinksFound(_)
        | Reply::LinksInside(_)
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
        (Reply::LinkEnds(page), Reply::LinkEnds(more)) => absorb(page, more),
        (Reply::Repos { page, .. }, Reply::Repos { page: more, .. }) => absorb(page, more),
        (Reply::OwnedRepos { page, .. }, Reply::OwnedRepos { page: more, .. }) => {
            absorb(page, more)
        }
        (Reply::Tree { page, .. }, Reply::Tree { page: more, .. }) => absorb(page, more),
        (Reply::Diff { page, .. }, Reply::Diff { page: more, .. }) => {
            forge_contract::join_diff_pages(&mut page.items, more.items);
            page.next = more.next;
        }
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

/// Who writes a repository beside its owner: those its policy lets write, narrowed to those
/// access's own list does while the roster binds the access role.
#[derive(PartialEq)]
pub(crate) struct Writing {
    pub write: Writers,
    pub access: Option<Writers>,
}

pub(crate) async fn writers(host: Host, program: String, repo: String) -> Result<Writing, Error> {
    let policy = host.query(ownership_contract::ask::Effective {
        program: program.clone(),
        key: forge_contract::owned_repo_key(&repo),
    });
    let key = forge_contract::repo_key(&repo);
    let access = policy_view::link::access_writers(&host, &program, &key).await?;
    let by_policy = (policy.await?).map_or(Writers::Anyone, |policy| policy.write);
    let write = match access.clone() {
        Some(access) => policy_view::link::narrower(by_policy, access),
        None => by_policy,
    };
    Ok(Writing { write, access })
}

pub(crate) async fn conversation(
    host: Host,
    at: conversations_contract::Address,
    viewer: Vec<forge_contract::Principal>,
    after: Option<Vec<u8>>,
) -> Result<Page<conversations_contract::MsgRow>, Error> {
    let page = conversations_contract::PageRequest::resume(after, LINES);
    let asked = conversations_contract::ask::Roots { at, viewer, page };
    let page = host.query(asked).await?;
    Ok((page.items, page.next))
}

pub(crate) async fn answers(
    host: Host,
    at: conversations_contract::Address,
    root_seq: u64,
    viewer: Vec<forge_contract::Principal>,
    after: Option<Vec<u8>>,
) -> Result<Page<conversations_contract::MsgRow>, Error> {
    let asked = conversations_contract::ask::RepliesBetween {
        resource: at.resource,
        root_seq,
        viewer,
        from: 0,
        before: None,
        page: conversations_contract::PageRequest::resume(after, LINES),
    };
    let (_, answers) = host.query(asked).await?;
    Ok((answers.items, answers.next))
}

pub(crate) fn change_conversation(program: &str, talk: &Talk) -> conversations_contract::Address {
    let resource = forge_contract::change_conversation(program, &talk.repo, talk.n);
    conversations_contract::Address::of(resource)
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
