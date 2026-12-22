//! Which reads the screen on display needs, and keeping them fresh. Every
//! read is cached under the `Query` that asked it; `sync` issues what the
//! screen lacks and drops what it no longer shows. A log is held a page at
//! a time (`logs`), every other read whole (`data`).
use std::collections::BTreeSet;

use view::Paged;
use view::prelude::*;

use crate::queries::{self, PAGE};
use crate::state::{ChangeTab, Filter, Forge, Progress, RepoTab, Talk};
use forge_contract::{ChangeFilter, ChangeState, PageRequest, Principal, Query, Reply};
use view::methods::HostBadge;

impl Forge {
    pub(crate) fn follow_blocks(&mut self, cx: &mut Context<Self>) {
        let cards = forge_contract::ask::RepoCards { page: PAGE };
        let requests = forge_contract::ask::ReviewRequests {
            principal: Principal::Account(0),
            page: PAGE,
        };
        let archived = forge_contract::ask::Archived {
            repo: String::new(),
        };
        cx.follow_reads::<forge_contract::Contract>(
            &[&cards, &requests, &archived],
            |forge, change, cx| match change {
                Ok(change) => forge.reconcile(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("forge's live heads", &refusal),
            },
        )
        .detach();
        let talk = conversations_contract::ask::Roots {
            at: queries::change_conversation(&Talk::default()),
            viewer: Vec::new(),
            page: PageRequest::every(),
        };
        cx.follow_reads::<::conversations_contract::Contract>(&[&talk], |forge, change, cx| {
            match change {
                Ok(change) => forge.chat_changed(change.as_ref(), cx),
                Err(refusal) => cx.log_refused("chat's live heads", &refusal),
            }
        })
        .detach();
        let accounts = identity_contract::ask::List {
            page: PageRequest::every(),
        };
        cx.follow_reads::<identity_contract::Contract>(&[&accounts], |forge, change, cx| {
            match change {
                Ok(_) => forge.reread_names(cx),
                Err(refusal) => cx.log_refused("identity's live heads", &refusal),
            }
        })
        .detach();
        policy_view::item::follow(cx, |forge, change, cx| match change {
            Ok(change) => forge.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
    }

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
            *self.names = Loadable::Idle;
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
            let (host, asked) = (cx.host(), query.clone());
            let page = move |after| queries::log_page(host.clone(), asked.clone(), after);
            let held = query.clone();
            let log = Paged::new(page, move |forge: &mut Forge| forge.logs.get_mut(&held), cx)
                .on_moved(Forge::sync);
            self.logs.insert(query, log);
            return;
        }
        self.ask(query, cx);
    }

    // What is there stays until the fresh answer lands; a read still out is left to land, and
    // asked once more after it. The read lives in its slot: a screen the reader leaves drops it.
    fn ask(&mut self, query: Query, cx: &mut Context<Self>) {
        let (at, again) = (query.clone(), query.clone());
        cx.reread_then(
            self,
            move |forge| forge.data.entry(at.clone()).or_default(),
            move |_, cx| queries::fetch(cx.host(), query),
            move |forge, cx| {
                if forge.data.contains_key(&again) {
                    forge.ask(again, cx);
                }
            },
            Self::sync,
        );
    }

    fn ask_writers(&mut self, repo: String, cx: &mut Context<Self>) {
        let (at, again) = (repo.clone(), repo.clone());
        cx.reread(
            self,
            move |forge| forge.writers.entry(at.clone()).or_default(),
            move |_, cx| queries::writers(cx.host(), repo),
            move |forge, cx| forge.ask_writers(again, cx),
        );
    }

    fn ask_conversation(&mut self, talk: Talk, cx: &mut Context<Self>) {
        let (at, again) = (talk.clone(), talk.clone());
        cx.reread(
            self,
            move |forge| forge.messages.entry(at.clone()).or_default(),
            move |forge, cx| queries::conversation(cx.host(), talk, forge.viewer()),
            move |forge, cx| forge.ask_conversation(again, cx),
        );
    }

    pub(crate) fn reread_writers(&mut self, cx: &mut Context<Self>) {
        let again: Vec<String> = self.writers.keys().cloned().collect();
        for repo in again {
            self.ask_writers(repo, cx);
        }
    }

    pub(crate) fn retry_writers(&mut self, cx: &mut Context<Self>) {
        self.writers.clear();
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn reconcile(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        if let Some(change) = change {
            self.block = self.block.max(change.height);
        }
        let pending = self.pending.len();
        self.pending
            .retain(|op| !matches!(op.progress, Progress::Accepted));
        if self.pending.len() != pending {
            cx.notify();
        }
        self.reread(
            |query| {
                change.is_none_or(|change| change.touches::<forge_contract::Contract, _>(query))
            },
            cx,
        );
    }

    // Asks again for the reads on screen that `touched` names. A log reads the pages it holds
    // again, not its whole history.
    fn reread(&mut self, touched: impl Fn(&Query) -> bool, cx: &mut Context<Self>) {
        for (query, log) in &mut self.logs {
            if touched(query) {
                log.reread(cx);
            }
        }
        let again: Vec<Query> = (self.data.keys())
            .filter(|query| touched(query))
            .cloned()
            .collect();
        for query in again {
            self.ask(query, cx);
        }
        self.sync(cx);
    }

    pub(crate) fn chat_changed(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let viewer = self.viewer();
        let touched = |at: conversations_contract::Address| {
            change.is_none_or(|change| {
                change.touches::<::conversations_contract::Contract, _>(
                    &conversations_contract::ask::Roots {
                        at,
                        viewer: viewer.clone(),
                        page: PageRequest::every(),
                    },
                )
            })
        };
        let again: Vec<Talk> = (self.messages.iter())
            .filter(|(talk, slot)| {
                touched(match slot.ready() {
                    Some(talked) => talked.at.clone(),
                    None => queries::change_conversation(talk),
                })
            })
            .map(|(talk, _)| talk.clone())
            .collect();
        for talk in again {
            self.ask_conversation(talk, cx);
        }
    }

    pub(crate) fn reread_names(&mut self, cx: &mut Context<Self>) {
        self.read_names(cx);
        self.read_avatars(cx);
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |forge| &mut forge.names,
            |_, cx| queries::roster(cx.host()),
            Self::read_names,
        );
    }

    // Each account's picture, read again; what is on screen stays until a
    // different set lands.
    pub(crate) fn read_avatars(&mut self, cx: &mut Context<Self>) {
        if self.pictures.is_none() {
            self.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        }
        let host = cx.host();
        let read = identity_contract::view::avatars(move |ask| host.query(ask));
        cx.land(read, |forge, read, cx| match read {
            Ok(avatars) => {
                if forge.avatars != avatars {
                    forge.avatars = avatars;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the pictures", &refusal),
        })
        .detach();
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
            self.ask_conversation(channel, cx);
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
        self.ask_writers(repo, cx);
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
