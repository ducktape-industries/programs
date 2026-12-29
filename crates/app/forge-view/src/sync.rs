//! Which reads the screen on display needs, and keeping them fresh: each is cached under the
//! `Query` that asked it, `sync` issues what the screen lacks and drops what it no longer shows,
//! and a list that may grow is held as far as it is scrolled.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use view::Paged;
use view::prelude::*;

use crate::queries::{self, PAGE, SCREEN};
use crate::state::{ChangeTab, Filter, Forge, RepoTab, Talk};
use forge_contract::{ChangeFilter, ChangeState, Query, Reply};
use view::accounts::{Accounts, Found};
use view::host::Page;
use view::methods::HostBadge;

type Lists<T> = BTreeMap<Query, Paged<T, Forge>>;

pub(crate) fn repos_query() -> Query {
    Query::RepoCards { page: SCREEN }
}

impl Forge {
    pub(crate) fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&next);
        let signer = &next.signer;
        let kept = (!signer.is_empty()).then(|| format!("reader/{signer}/settled"));
        self.fences.screens().keep_at(kept, cx);
        if self.session_unread.take().is_some() {
            cx.notify();
        }
        if next == self.session {
            return;
        }
        let reads_otherwise =
            (&next.signer, &next.runs_as) != (&self.session.signer, &self.session.runs_as);
        let was_on = std::mem::replace(&mut self.session, next).chain_id;
        let left_a_network = !was_on.is_empty() && was_on != self.session.chain_id;
        if left_a_network {
            self.follow_accounts(cx);
        }
        self.ask_labels(cx);
        if reads_otherwise {
            self.data.clear();
            self.whole.clear();
            self.writers.clear();
            self.logs.clear();
            self.cards.clear();
            self.refs.clear();
            self.changes.clear();
            self.messages.clear();
        }
        if somebody_else {
            self.settings_forms.clear();
            self.notice.clear();
        }
        cx.notify();
        self.sync(cx);
    }

    pub(crate) fn read(&mut self, query: Query, cx: &mut Context<Self>) {
        match &query {
            Query::Log { .. } => self.page_through(
                query,
                |forge| &mut forge.logs,
                cx,
                |reply| match reply {
                    Reply::Log { page, .. } => Some((page.items, page.next)),
                    _ => None,
                },
            ),
            Query::RepoCards { .. } => self.page_through(
                query,
                |forge| &mut forge.cards,
                cx,
                |reply| match reply {
                    Reply::RepoCards { page, .. } => Some((page.items, page.next)),
                    _ => None,
                },
            ),
            Query::RefsUnder { .. } => self.page_through(
                query,
                |forge| &mut forge.refs,
                cx,
                |reply| match reply {
                    Reply::RefsUnder(page) => Some((page.items, page.next)),
                    _ => None,
                },
            ),
            Query::ChangesListed { .. } => self.page_through(
                query,
                |forge| &mut forge.changes,
                cx,
                |reply| match reply {
                    Reply::ChangesListed(page) => Some((page.items, page.next)),
                    _ => None,
                },
            ),
            _ if self.data.contains_key(&query) => {}
            _ => {
                self.data.insert(query.clone(), Reread::default());
                self.read_reply(query, cx);
            }
        }
    }

    fn page_through<T: PartialEq + Clone + 'static>(
        &mut self,
        query: Query,
        lists: fn(&mut Forge) -> &mut Lists<T>,
        cx: &mut Context<Self>,
        rows: fn(Reply) -> Option<Page<T>>,
    ) {
        if lists(self).contains_key(&query) {
            return;
        }
        let asked = query.clone();
        let page = move |reading: &Reading, after| {
            queries::page(reading.host(), asked.clone(), after, rows)
        };
        let held = query.clone();
        let list = Paged::new(
            page,
            move |forge: &mut Forge| lists(forge).get_mut(&held),
            cx,
        );
        lists(self).insert(query, list.on_moved(Forge::sync));
    }

    pub(crate) fn read_on(&self, query: &Query) {
        fn on<T: PartialEq + 'static>(list: Option<&Paged<T, Forge>>) {
            if let Some(list) = list {
                list.show(0..list.count());
            }
        }
        match query {
            Query::RepoCards { .. } => on(self.cards.get(query)),
            Query::RefsUnder { .. } => on(self.refs.get(query)),
            Query::ChangesListed { .. } => on(self.changes.get(query)),
            _ => {}
        }
    }

    /// A person's press for the page a list has not read: one that was refused is asked for again,
    /// which drawing the list leaves alone.
    pub(crate) fn read_more(&mut self, query: &Query, cx: &mut Context<Self>) {
        fn on<T: PartialEq + Clone + 'static>(
            list: Option<&mut Paged<T, Forge>>,
            cx: &mut Context<Forge>,
        ) {
            if let Some(list) = list {
                list.more(cx);
            }
        }
        match query {
            Query::RepoCards { .. } => on(self.cards.get_mut(query), cx),
            Query::RefsUnder { .. } => on(self.refs.get_mut(query), cx),
            Query::ChangesListed { .. } => on(self.changes.get_mut(query), cx),
            Query::Log { .. } => on(self.logs.get_mut(query), cx),
            _ => {}
        }
    }

    /// A search looks through the whole list, and a link is told apart from every ref past the one it
    /// names, so what such a list has not read yet is read on.
    pub(crate) fn settle_whole_lists(&self) {
        let repositories = (!self.search.is_blank()).then(repos_query);
        let changes =
            (!self.change_search.is_blank()).then(|| self.changes_query(&self.repo_name()));
        let searched = repositories.into_iter().chain(changes.flatten());
        for query in searched.chain(self.refs_past_browsed()) {
            self.read_on(&query);
        }
    }

    fn read_reply(&mut self, query: Query, cx: &mut Context<Self>) {
        if !self.data.contains_key(&query) {
            return;
        }
        let (at, asked, again) = (query.clone(), query.clone(), query);
        cx.reread_then(
            self,
            move |forge| forge.data.entry(at.clone()).or_default(),
            move |_, reading| queries::fetch(reading.host(), asked),
            move |forge, cx| forge.read_reply(again, cx),
            Forge::sync,
        );
    }

    /// What landed with its first page alone reads on by itself, behind what is shown.
    fn read_on_what_was_cut(&mut self, cx: &mut Context<Self>) {
        let (read, whole) = (&self.data, &self.whole);
        let is_cut = |query: &Query, slot: &Reread<Rc<Reply>>| {
            let goes_on = slot.ready().is_some_and(|reply| queries::goes_on(reply));
            goes_on && !whole.contains_key(query)
        };
        let cut: Vec<Query> = read
            .iter()
            .filter(|(query, slot)| is_cut(query, slot))
            .map(|(query, _)| query.clone())
            .collect();
        for query in cut {
            self.whole.insert(query.clone(), Reread::default());
            self.read_rest(query, cx);
        }
    }

    /// Between two commits a diff is the same whenever it is read, so once it is read to its end
    /// nothing more is heard of its later pages.
    fn read_rest(&mut self, query: Query, cx: &mut Context<Self>) {
        if !self.whole.contains_key(&query) {
            return;
        }
        let Some(first) = self.data.get(&query).and_then(|slot| slot.ready()).cloned() else {
            return;
        };
        let (at, asked) = (query.clone(), query.clone());
        let (again, read) = (query.clone(), query);
        cx.reread_then(
            self,
            move |forge| forge.whole.entry(at.clone()).or_default(),
            move |_, reading| queries::rest(reading.host(), asked, first),
            move |forge, cx| forge.read_rest(again, cx),
            move |forge, cx| {
                let landed = forge.whole.get_mut(&read);
                if let Some(whole) = landed.filter(|slot| slot.ready().is_some()) {
                    whole.rest();
                }
                forge.sync(cx);
            },
        );
    }

    fn read_talk(&mut self, talk: Talk, cx: &mut Context<Self>) {
        let at = queries::change_conversation(self.program(), &talk);
        let viewer = self.viewer();
        let page = move |reading: &Reading, after| {
            queries::conversation(reading.host(), at.clone(), viewer.clone(), after)
        };
        let held = talk.clone();
        let lines = Paged::new(
            page,
            move |forge: &mut Forge| forge.messages.get_mut(&held),
            cx,
        );
        self.messages
            .insert(talk, lines.on_moved(Forge::settle_via));
    }

    pub(crate) fn show_earlier_lines(&mut self, cx: &mut Context<Self>) {
        let lines = self.talk().and_then(|talk| self.messages.get_mut(&talk));
        if let Some(lines) = lines {
            lines.more(cx);
        }
    }

    fn read_writers(&mut self, repo: String, cx: &mut Context<Self>) {
        let held = self.writers.contains_key(&repo);
        if !held {
            return;
        }
        let (at, asked, again) = (repo.clone(), repo.clone(), repo);
        let program = self.program().to_owned();
        cx.reread(
            self,
            move |forge| forge.writers.entry(at.clone()).or_default(),
            move |_, reading| queries::writers(reading.host(), program, asked),
            move |forge, cx| forge.read_writers(again, cx),
        );
    }

    pub(crate) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow_then(
            cx,
            |forge| &mut forge.accounts,
            |forge, cx| forge.fences.screens().wear(forge.accounts.faces(), cx),
        );
    }

    pub(crate) fn settle_people(&mut self, cx: &mut Context<Self>) {
        match self.people_sought() {
            Some(text) => Found::look(
                self,
                &text,
                cx,
                |forge| &mut forge.people,
                |forge| &mut forge.accounts,
            ),
            None => self.people.close(),
        }
    }

    pub(crate) fn show_more_people(&mut self, cx: &mut Context<Self>) {
        Found::show_more(
            self,
            cx,
            |forge| &mut forge.people,
            |forge| &mut forge.accounts,
        );
    }

    pub(crate) fn retry_writers(&mut self, cx: &mut Context<Self>) {
        self.writers.clear();
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn retry_conversation(&mut self, cx: &mut Context<Self>) {
        if let Some(channel) = self.talk() {
            self.messages.remove(&channel);
        }
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn retry(&mut self, query: Query, cx: &mut Context<Self>) {
        self.data.remove(&query);
        self.whole.remove(&query);
        self.logs.remove(&query);
        self.cards.remove(&query);
        self.refs.remove(&query);
        self.changes.remove(&query);
        self.read(query, cx);
        cx.notify();
    }

    pub(crate) fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.framing_heard || self.message_alone().is_some() {
            return;
        }
        self.land_link(cx);
        self.land_goto(cx);
        self.land_reveal();
        self.seat_editor(cx);
        self.hold_policies(cx);
        self.seat_settings();
        self.seat_reply();
        self.seat_menu();
        self.settle_line();
        self.ask_what_became_of_it(cx);
        let needed = self.needed();
        let keys: BTreeSet<&Query> = needed.iter().collect();
        self.data.retain(|query, _| keys.contains(query));
        self.whole.retain(|query, _| keys.contains(query));
        self.diff_cache.drop_unshared();
        self.lines.drop_unshown();
        self.logs.retain(|query, _| keys.contains(query));
        self.cards.retain(|query, _| keys.contains(query));
        self.refs.retain(|query, _| keys.contains(query));
        self.changes.retain(|query, _| keys.contains(query));
        for query in needed {
            self.read(query, cx);
        }
        self.read_on_what_was_cut(cx);
        self.settle_badge(cx);
        self.sync_writers(cx);
        self.settle_ci(cx);
        self.settle_via(cx);
        let open = self.talk();
        self.messages.retain(|talk, _| open.as_ref() == Some(talk));
        let unread = open.filter(|talk| !self.messages.contains_key(talk));
        if let Some(talk) = unread {
            self.read_talk(talk, cx);
        }
    }

    fn sync_writers(&mut self, cx: &mut Context<Self>) {
        let open = self.nav.repo.clone();
        self.writers.retain(|repo, _| open.as_ref() == Some(repo));
        let Some(repo) = open else {
            return;
        };
        if self.writers.contains_key(&repo) {
            return;
        }
        self.writers.insert(repo.clone(), Reread::default());
        self.read_writers(repo, cx);
    }

    fn settle_badge(&mut self, cx: &mut Context<Self>) {
        let waiting = self
            .judgment_query()
            .and_then(|query| match self.ready(&query)? {
                Reply::ReviewRequests { page, .. } => Some(!page.items.is_empty()),
                _ => None,
            })
            .unwrap_or(false);
        let badge = i64::from(waiting);
        if self.badge != Some(badge) {
            self.badge = Some(badge);
            cx.host().notify::<HostBadge>(badge);
        }
    }

    pub(crate) fn needed(&self) -> Vec<Query> {
        let mut wanted = vec![repos_query()];
        wanted.extend(self.judgment_query());
        let Some(repo) = self.nav.repo.clone() else {
            return wanted;
        };
        wanted.push(self.repo_query());
        wanted.push(self.archived_query());
        wanted.push(self.card_query());
        wanted.extend(self.head_query());
        wanted.extend(self.linked_refs_query());
        wanted.extend(self.refs_past_browsed());
        wanted.extend(self.menu_query());
        wanted.extend(self.form_compare_query());
        match self.nav.change {
            Some(n) => wanted.extend(self.change_reads(&repo, n)),
            None => wanted.extend(self.tab_reads(repo)),
        }
        wanted
    }

    fn tab_reads(&self, repo: String) -> Vec<Query> {
        let blob = |oid: String| Query::Blob {
            repo: repo.clone(),
            oid,
            range: None,
        };
        match self.nav.tab {
            RepoTab::Readme => {
                let readme = self.readme().map(|(_, oid)| blob(oid));
                self.tree_query(Vec::new())
                    .into_iter()
                    .chain(readme)
                    .collect()
            }
            RepoTab::Code => {
                let open = self.nav.blob.as_ref().map(|(_, oid)| blob(oid.clone()));
                self.tree_queries().into_iter().chain(open).collect()
            }
            RepoTab::Commits if self.tree_query(Vec::new()).is_none() => Vec::new(),
            RepoTab::Commits => {
                let open = self.nav.commit.as_deref();
                std::iter::once(self.log_query())
                    .chain(open.into_iter().flat_map(|oid| self.commit_reads(oid)))
                    .collect()
            }
            RepoTab::Changes => self.changes_query(&repo).into_iter().collect(),
            RepoTab::Refs => std::iter::once(self.refs_query())
                .chain(self.compares_queries())
                .collect(),
            RepoTab::Settings => Vec::new(),
        }
    }

    fn commit_reads(&self, oid: &str) -> Vec<Query> {
        let mut wanted = Vec::new();
        let shown = self.shown_log().and_then(|log| self.logs.get(&log));
        let held = shown.is_none_or(|log| {
            log.is_loading() || log.rows().iter().any(|commit| commit.oid == oid)
        });
        if !held {
            wanted.push(self.commit_query(oid));
        }
        wanted.extend(self.commit_diff_query(oid));
        wanted
    }

    fn change_reads(&self, repo: &str, n: u64) -> Vec<Query> {
        let mut wanted = vec![Query::Change {
            repo: repo.to_owned(),
            n,
            page: PAGE,
        }];
        wanted.extend(self.merge_query());
        wanted.extend(self.merge_asked_query());
        let (Some(_), Some(_)) = (self.change(), self.endpoints()) else {
            return wanted;
        };
        wanted.extend(self.compare_query());
        if self.shows_checks() {
            wanted.extend(self.check_reads());
            wanted.extend(self.line_reads());
        }
        if self.nav.change_tab == ChangeTab::Commits {
            wanted.extend(self.shown_log());
            let open = self.nav.commit.as_deref();
            wanted.extend(open.into_iter().flat_map(|oid| self.commit_reads(oid)));
        }
        let lists_files = self.touch || self.nav.change_tab == ChangeTab::Files;
        let is_counted = |diff: &Query| lists_files || self.ready(diff).is_some();
        wanted.extend(self.diff_query().filter(is_counted));
        wanted
    }

    pub(crate) fn changes_query(&self, repo: &str) -> Option<Query> {
        let me = self.me_principal();
        let state = match self.filter {
            Filter::Judgment => return self.judgment_query(),
            Filter::Merged => Some(ChangeState::Merged),
            Filter::Closed => Some(ChangeState::Closed),
            Filter::Open => Some(ChangeState::Open),
            Filter::Authored | Filter::Involves => None,
        };
        let personal = matches!(self.filter, Filter::Authored | Filter::Involves);
        if personal && me.is_none() {
            return None;
        }
        Some(Query::ChangesListed {
            repo: repo.to_owned(),
            filter: ChangeFilter {
                state,
                author: me.clone().filter(|_| self.filter == Filter::Authored),
                involves: me.filter(|_| self.filter == Filter::Involves),
            },
            page: PAGE,
        })
    }
}
