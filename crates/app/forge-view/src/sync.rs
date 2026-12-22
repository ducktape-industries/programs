//! Which reads the screen on display needs, and keeping them fresh. Every
//! read is cached under the `Query` that asked it; `sync` issues what the
//! screen lacks and drops what it no longer shows. A log is held a page at
//! a time (`logs`), every other read whole (`data`).
use std::collections::BTreeSet;

use view::Paged;
use view::prelude::*;

use crate::queries::{self, PAGE};
use crate::state::{ChangeTab, Filter, Forge, RepoTab, Talk};
use forge_contract::{ChangeFilter, ChangeState, Query, Reply};
use view::methods::HostBadge;

impl Forge {
    pub(crate) fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let signer = &next.signer;
        let kept = (!signer.is_empty()).then(|| format!("reader/{signer}/settled"));
        self.fences.screens().keep_at(kept, cx);
        if next == self.session {
            return;
        }
        let reader_changed = next.signer != self.session.signer;
        self.session = next;
        if reader_changed {
            self.names = Reread::default();
            self.read_names(cx);
            self.data.clear();
            self.writers.clear();
            self.logs.clear();
        }
        cx.notify();
        self.sync(cx);
    }

    pub(crate) fn read(&mut self, query: Query, cx: &mut Context<Self>) {
        if self.data.contains_key(&query) || self.logs.contains_key(&query) {
            return;
        }
        if matches!(query, Query::Log { .. }) {
            let asked = query.clone();
            let page = move |reading: &Reading, after| {
                queries::log_page(reading.host(), asked.clone(), after)
            };
            let held = query.clone();
            let log = Paged::new(page, move |forge: &mut Forge| forge.logs.get_mut(&held), cx)
                .on_moved(Forge::sync);
            self.logs.insert(query, log);
            return;
        }
        self.data.insert(query.clone(), Reread::default());
        self.read_reply(query, cx);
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

    fn read_talk(&mut self, talk: Talk, cx: &mut Context<Self>) {
        let held = self.messages.contains_key(&talk);
        if !held {
            return;
        }
        let viewer = self.viewer();
        let (at, asked, again) = (talk.clone(), talk.clone(), talk);
        cx.reread(
            self,
            move |forge| forge.messages.entry(at.clone()).or_default(),
            move |_, reading| queries::conversation(reading.host(), asked, viewer),
            move |forge, cx| forge.read_talk(again, cx),
        );
    }

    fn read_writers(&mut self, repo: String, cx: &mut Context<Self>) {
        let held = self.writers.contains_key(&repo);
        if !held {
            return;
        }
        let (at, asked, again) = (repo.clone(), repo.clone(), repo);
        cx.reread(
            self,
            move |forge| forge.writers.entry(at.clone()).or_default(),
            move |_, reading| queries::writers(reading.host(), asked),
            move |forge, cx| forge.read_writers(again, cx),
        );
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |forge| &mut forge.names,
            |_, reading| queries::roster(reading.host()),
            Forge::read_names,
        );
    }

    pub(crate) fn retry_writers(&mut self, cx: &mut Context<Self>) {
        self.writers.clear();
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn read_avatars(&mut self, cx: &mut Context<Self>) {
        if self.pictures.is_none() {
            self.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        }
        cx.reread(
            self,
            |forge| &mut forge.avatars,
            |_, reading| {
                let host = reading.host();
                identity_contract::view::avatars(move |ask| host.query(ask))
            },
            Forge::read_avatars,
        );
    }

    pub(crate) fn retry_conversation(&mut self, cx: &mut Context<Self>) {
        if let Some(channel) = self.open_talk() {
            self.messages.remove(&channel);
        }
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn retry(&mut self, query: Query, cx: &mut Context<Self>) {
        self.data.remove(&query);
        self.logs.remove(&query);
        self.read(query, cx);
        cx.notify();
    }

    pub(crate) fn sync(&mut self, cx: &mut Context<Self>) {
        self.land_link(cx);
        self.land_goto();
        self.land_reveal();
        self.seat_reply();
        let needed = self.needed();
        let keys: BTreeSet<&Query> = needed.iter().collect();
        self.data.retain(|query, _| keys.contains(query));
        self.diff_cache.drop_unshared();
        self.logs.retain(|query, _| keys.contains(query));
        for query in needed {
            self.read(query, cx);
        }
        self.settle_badge(cx);
        self.sync_writers(cx);
        let Some(channel) = self.open_talk() else {
            self.messages.clear();
            return;
        };
        if !self.messages.contains_key(&channel) {
            self.messages.insert(channel.clone(), Reread::default());
            self.read_talk(channel, cx);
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

    fn needed(&self) -> Vec<Query> {
        let mut wanted = vec![Query::RepoCards { page: PAGE }];
        wanted.extend(self.judgment_query());
        let Some(repo) = self.nav.repo.clone() else {
            return wanted;
        };
        wanted.push(self.repo_query());
        wanted.push(self.archived_query());
        wanted.push(self.refs_query());
        wanted.extend(self.open_changes_query());
        if self.touch {
            wanted.extend(self.form_compare_query());
        }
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
            RepoTab::Refs => self.compares_query().into_iter().collect(),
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
        let (Some(_), Some(_)) = (self.change(), self.endpoints()) else {
            return wanted;
        };
        wanted.extend(self.compare_query());
        let talking = self.touch || self.nav.change_tab == ChangeTab::Conversation;
        if talking {
            wanted.extend(self.check_reads());
        }
        if self.nav.change_tab == ChangeTab::Commits {
            wanted.extend(self.shown_log());
            let open = self.nav.commit.as_deref();
            wanted.extend(open.into_iter().flat_map(|oid| self.commit_reads(oid)));
        }
        if self.touch || self.nav.change_tab == ChangeTab::Files {
            wanted.extend(self.diff_query());
        }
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
        Some(Query::Changes {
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
