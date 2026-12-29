//! What the screens read out of the view: the replies that have landed,
//! picked by the query that asked them, and the reader's own identity.
use std::rc::Rc;
use view::prelude::*;

use crate::navigate::branch_over;
use crate::queries::{PAGE, SCREEN};
use crate::state::{
    self, Anchor, ChangeTab, Dropdown, Forge, Menu, Nav, Progress, RepoTab, Scope, SettingsForm,
    Sheet, Talk,
};
use crate::via::Act;
use crate::words::{self, ref_label};
use conversations_contract::MsgRow;
use forge_contract::Principal;
use forge_contract::{
    Bounds, Change, ChangeState, ChangeSummary, CheckState, CommitInfo, CommitStatus, Comparison,
    FileDiff, MergeStanding, MergeWay, Op, PageRequest, PageResponse, Query, RefKind, Reply,
    RepoCard, RepoInfo, Review, Revision, Settings, Side, Tally, Verdict,
};
use identity_contract::Kind;
use ownership_contract::{Party, Writers};
use view::Paged;
use view::accounts::Names;
use view::faces::{Faces, Wearer};
use view::methods::KeyState;
use view::nobody::Nobody;

pub(crate) const BRANCHES: &[u8] = RefKind::Branch.under().as_bytes();
pub(crate) const TAGS: &[u8] = RefKind::Tag.under().as_bytes();

fn kind(tags: bool) -> &'static [u8] {
    if tags { TAGS } else { BRANCHES }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckGroup {
    pub(crate) commit: String,
}

pub(crate) fn standing_checks(said: &[CommitStatus]) -> Vec<&CommitStatus> {
    let gave_way = |check: &CommitStatus| matches!(check.state, CheckState::Superseded { .. });
    let ran_again = |check: &CommitStatus| {
        said.iter()
            .any(|other| other.context == check.context && !gave_way(other))
    };
    said.iter()
        .filter(|check| !gave_way(check) || !ran_again(check))
        .collect()
}

/// The open change, as its screens read it: the record, its two current
/// endpoints (either can be gone) and the reviews landed so far.
pub(crate) type OpenChange<'a> = (
    &'a Change,
    &'a Option<String>,
    &'a Option<String>,
    &'a PageResponse<Review>,
);

/// Why the two ends of a change are not set side by side.
pub(crate) enum Uncompared<'a> {
    Reading,
    Refused(&'a Error),
    /// The branch that is gone.
    Gone(String),
}

/// A diff file's path: its new one, or the old one of a file it deletes.
pub(crate) fn path_of(file: &FileDiff) -> Option<Vec<u8>> {
    file.new_path.clone().or_else(|| file.old_path.clone())
}

/// Whether what `only` shows of a diff (every file, where it names none) may still grow: the diff
/// goes on, and the file is past the pages read or the last of them, which a page may cut.
pub(crate) fn reads_on(page: &PageResponse<FileDiff>, only: Option<&[u8]>) -> bool {
    let read_whole = |only: &[u8]| {
        let mut read = page.items.iter().rev().skip(1);
        read.any(|file| path_of(file).as_deref() == Some(only))
    };
    page.next.is_some() && !only.is_some_and(read_whole)
}

/// A revision's name as bytes: a ref's full name, or a commit's hex.
pub(crate) fn revision_name(revision: &Revision) -> Vec<u8> {
    match revision {
        Revision::Ref(name) => name.clone(),
        Revision::Oid(oid) => oid.clone().into_bytes(),
    }
}

/// The lines `files` add and remove, all told.
pub(crate) fn totals<'a>(files: impl IntoIterator<Item = &'a FileDiff>) -> (u64, u64) {
    files.into_iter().fold((0, 0), |(added, deleted), file| {
        (added + file.additions, deleted + file.deletions)
    })
}

/// A commit's first line (Expo `parts.tsx` `summaryOf`).
pub(crate) fn summary_of(commit: &CommitInfo) -> String {
    String::from_utf8_lossy(&commit.message)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// What a commit says past the first line, which heads it.
pub(crate) fn body_of(commit: &CommitInfo) -> Option<String> {
    let message = String::from_utf8_lossy(&commit.message);
    let (_, body) = message.split_once('\n')?;
    let body = body.trim_start_matches(['\r', '\n']).trim_end();
    (!body.is_empty()).then(|| body.to_owned())
}

/// What a line in the open change's room is, read from forge's records
/// rather than its text ([`Forge::change_event`]).
pub(crate) enum ChangeEvent<'a> {
    /// what a reader said there
    Reply,
    /// forge's line for a review
    Review(&'a Review),
    /// forge's first line: the change opened
    Opened,
    /// forge's line for the merge: who merged it, and its commit
    Merged {
        by: Option<&'a Principal>,
        oid: &'a str,
    },
    /// forge's line for the close: who closed it
    Closed { by: Option<&'a Principal> },
    /// forge's line for something else that happened, in its notice's own words
    Told,
}

/// Who reviewed the open change: each reviewer's latest verdict, in the
/// place of their first review (Expo's `Map.set`), then each asked who
/// has not answered.
pub(crate) struct Standings<'a> {
    pub answered: Vec<Answered<'a>>,
    pub asked: Vec<&'a Principal>,
}

/// A reviewer's latest verdict, and whether it is of an earlier commit of the change.
pub(crate) struct Answered<'a> {
    pub who: &'a Principal,
    /// the block its review landed in
    pub height: u64,
    pub verdict: Verdict,
    pub outdated: bool,
}

/// A published line comment of the open change, at its anchor.
#[derive(Clone, Hash)]
pub(crate) struct Published {
    pub anchor: Anchor,
    pub author: String,
    pub body: String,
    /// the block its review landed in
    pub height: u64,
    /// its review is pinned at a head the change has moved on from
    pub outdated: bool,
}

/// How two branches stand: still compared, or what came of it.
pub(crate) enum Standing {
    Comparing,
    Said(String),
}

/// A read, in the three states a screen draws.
pub(crate) enum Stage<'a, T = Reply> {
    Loading,
    Failed(&'a Error),
    Ready(&'a T),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Writer {
    Party(Party),
    Everyone,
}

impl Writer {
    pub(crate) fn rows(write: &Writers) -> Vec<Writer> {
        match write {
            Writers::Owner => Vec::new(),
            Writers::Listed(parties) => parties.iter().cloned().map(Writer::Party).collect(),
            Writers::Anyone => vec![Writer::Everyone],
        }
    }

    pub(crate) fn account(&self) -> Option<u64> {
        match self {
            Writer::Party(Party::Account(number)) => Some(*number),
            Writer::Party(_) | Writer::Everyone => None,
        }
    }

    pub(crate) fn key(&self) -> String {
        match self {
            Writer::Party(Party::Account(number)) => format!("acct-{number}"),
            Writer::Party(Party::Program(program)) => format!("program-{program}"),
            Writer::Party(Party::Group(group)) => format!("group-{group}"),
            Writer::Party(Party::Vote) => "vote".into(),
            Writer::Everyone => "everyone".into(),
        }
    }
}

impl Forge {
    /// The reader's account number, as the host resolved it.
    pub(crate) fn my_account(&self) -> Option<u64> {
        self.session.account
    }

    pub(crate) fn nobody(&self) -> Option<Nobody> {
        let account = self.my_account();
        Nobody::of(&self.session.chain_id, account, self.key.as_ref())
    }

    /// Whether no key opens here, so that whoever is here only reads: what writes is left out for them,
    /// where a key that holds no account yet, or one still locked, sees it drawn off.
    pub(crate) fn only_reads(&self) -> bool {
        self.key == Some(KeyState::Absent)
    }

    /// The reader as a principal: their account; nobody while their seated key
    /// holds none. [`Principal::writer`] is the one rule every view gates its
    /// writes on, as `ExecCtx::sender` refuses them.
    pub(crate) fn me_principal(&self) -> Option<Principal> {
        Principal::writer(self.my_account())
    }

    /// Whether the reader writes at all: connected, and an account to write
    /// as. A key that holds none reads everything and writes nothing.
    pub(crate) fn may_write(&self) -> bool {
        self.session.connected && self.me_principal().is_some()
    }

    pub(crate) fn writes_repo(&self) -> bool {
        self.owns_repo() || (self.may_write() && self.is_let_write())
    }

    /// Whether the reader owns the open repository: only the owner changes
    /// its settings and writers.
    pub(crate) fn owns_repo(&self) -> bool {
        let (Some(me), Some((info, _))) = (self.me_principal(), self.repo()) else {
            return false;
        };
        self.may_write() && info.repo.owner == me
    }

    /// What a read shows now: its whole once that has landed or was refused, else its first page.
    fn shown(&self, query: &Query) -> Option<&Loadable<Rc<Reply>>> {
        let whole = self.whole.get(query);
        let whole = whole.filter(|slot| slot.ready().is_some() || slot.failed().is_some());
        whole.or_else(|| self.data.get(query)).map(|slot| &**slot)
    }

    pub(crate) fn stage(&self, query: &Query) -> Stage<'_> {
        match self.shown(query) {
            Some(Loadable::Ready(reply) | Loadable::Reloading(reply, _)) => Stage::Ready(reply),
            Some(Loadable::Failed(refusal)) => Stage::Failed(refusal),
            _ => Stage::Loading,
        }
    }

    /// The reply a read shows, shared: for a screen that keeps a layout of it.
    pub(crate) fn shared(&self, query: &Query) -> Option<Rc<Reply>> {
        self.shown(query)?.ready().cloned()
    }

    pub(crate) fn ready(&self, query: &Query) -> Option<&Reply> {
        match self.stage(query) {
            Stage::Ready(reply) => Some(reply),
            _ => None,
        }
    }

    pub(crate) fn repo_name(&self) -> String {
        self.nav.repo.clone().unwrap_or_default()
    }

    /// `duck://<chain>/@ducktape-industries/forge/<name>`: the repository's
    /// clone address and link, minted by ducklink from the session's chain
    /// id (`<label>#<salt>`) and the id forge runs under there; a placeholder
    /// `duck://<network>/…` while no chain is known.
    pub(crate) fn repo_link(&self, name: &str) -> String {
        self.whole_link(name).unwrap_or_else(|| {
            let segments = forge_contract::repo_segments(name);
            let path = ducklink::path(self.program(), &segments).unwrap_or_default();
            format!("duck://<network>/{path}")
        })
    }

    /// A whole repository's link; `None` while no chain is known.
    pub(crate) fn whole_link(&self, name: &str) -> Option<String> {
        self.link(self.program(), &forge_contract::repo_segments(name))
    }

    /// The id forge runs under on this network, which its links, policies and conversations name it by.
    pub(crate) fn program(&self) -> &str {
        self.session.runs_as(forge_contract::PROGRAM)
    }

    /// `duck://<chain>/<program>/<segments…>`, minted by ducklink from the
    /// session's chain id; `None` while no chain is known, when a Copy
    /// link has nothing to copy.
    pub(crate) fn link(&self, program: &str, segments: &[&str]) -> Option<String> {
        ducklink::mint(&self.session.chain_id, program, segments)
    }

    pub(crate) fn change_link(&self, n: u64) -> Option<String> {
        let path = forge_contract::change_path(&self.repo_name(), n);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        self.link(self.program(), &path)
    }

    pub(crate) fn commit_link(&self, commit: &str) -> Option<String> {
        let path = forge_contract::commit_path(&self.repo_name(), commit);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        self.link(self.program(), &path)
    }

    pub(crate) fn check_log(&self, status: &CommitStatus) -> Option<String> {
        let url = status.url.as_deref()?;
        if url.contains("://") {
            return Some(url.to_owned());
        }
        let path = files_contract::paths::segments(url).ok()?;
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        self.link(self.session.runs_as(files_contract::PROGRAM), &path)
    }

    pub(crate) fn copy(
        &mut self,
        text: String,
        control: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        design::copies(text, control, |forge| &mut forge.on_page.answers, cx);
    }

    pub(crate) fn repo_query(&self) -> Query {
        Query::Repo {
            repo: self.repo_name(),
        }
    }

    pub(crate) fn card_query(&self) -> Query {
        Query::RepoCard {
            repo: self.repo_name(),
        }
    }

    pub(crate) fn card(&self) -> Option<&RepoCard> {
        match self.ready(&self.card_query())? {
            Reply::RepoCard(card) => Some(card),
            _ => None,
        }
    }

    pub(crate) fn refs_under(&self, prefix: &[u8]) -> Query {
        Query::RefsUnder {
            repo: self.repo_name(),
            prefix: prefix.to_vec(),
            page: PAGE,
        }
    }

    pub(crate) fn refs_query(&self) -> Query {
        self.refs_under(match (self.touch, self.refs_tags) {
            (false, _) => b"refs/",
            (true, true) => TAGS,
            (true, false) => BRANCHES,
        })
    }

    pub(crate) fn head_query(&self) -> Option<Query> {
        let name = self.head_name();
        let over = branch_over(&name);
        name.starts_with(b"refs/").then(|| Query::RefsNamed {
            repo: self.repo_name(),
            names: std::iter::once(name).chain(over).collect(),
        })
    }

    pub(crate) fn resolves(&self) -> bool {
        self.head_query()
            .is_none_or(|query| self.ready(&query).is_some())
    }

    pub(crate) fn is_absent(&self) -> bool {
        let refused = match self.stage(&self.repo_query()) {
            Stage::Failed(refusal) => refusal,
            _ => return false,
        };
        refused.code == error::code::NOT_FOUND
    }

    pub(crate) fn is_unborn(&self) -> bool {
        self.repo()
            .is_some_and(|(info, _)| info.repo.refs_count == 0)
    }

    pub(crate) fn repo(&self) -> Option<(&RepoInfo, &Bounds)> {
        match self.ready(&self.repo_query())? {
            Reply::Repo { repo, bounds, .. } => Some((repo, bounds)),
            _ => None,
        }
    }

    // whether forge holds the open repository archived, the badge its header wears
    pub(crate) fn archived_query(&self) -> Query {
        Query::Archived {
            repo: self.repo_name(),
        }
    }

    // a read that has not landed, or was refused, draws no badge
    pub(crate) fn archived(&self) -> bool {
        matches!(
            self.ready(&self.archived_query()),
            Some(Reply::Archived { archived: true, .. })
        )
    }

    pub(crate) fn writers_stage(&self) -> Stage<'_, Writers> {
        let slot = self
            .nav
            .repo
            .as_ref()
            .and_then(|repo| self.writers.get(repo))
            .map(|slot| &**slot);
        match slot {
            Some(Loadable::Ready(writing) | Loadable::Reloading(writing, _)) => {
                Stage::Ready(&writing.write)
            }
            Some(Loadable::Failed(refusal)) => Stage::Failed(refusal),
            Some(Loadable::Idle | Loadable::Loading(_)) | None => Stage::Loading,
        }
    }

    pub(crate) fn writers(&self) -> Option<&Writers> {
        match self.writers_stage() {
            Stage::Ready(list) => Some(list),
            Stage::Loading | Stage::Failed(_) => None,
        }
    }

    pub(crate) fn writer_name(&self, writer: &Writer) -> String {
        match writer {
            Writer::Party(party) => policy_view::party(party, self.names()),
            Writer::Everyone => say!(everyone).to_owned(),
        }
    }

    pub(crate) fn dropdown(&self) -> Option<&Dropdown> {
        self.on_page.dropdown.as_ref()
    }

    pub(crate) fn menu(&self) -> Option<Menu> {
        self.dropdown().map(|open| open.menu)
    }

    /// The row of the open dropdown the arrows are on, or its first.
    pub(crate) fn menu_row(&self) -> usize {
        self.dropdown().and_then(|open| open.cursor).unwrap_or(0)
    }

    pub(crate) fn menu_on_tags(&self) -> bool {
        self.dropdown().is_some_and(|open| open.tags)
    }

    /// The branches (or `tags`) a dropdown lists, in its order: the
    /// default branch first, each kept while its name holds what the
    /// dropdown's filter box does, in any case.
    fn menu_refs(&self, tags: bool) -> Vec<Vec<u8>> {
        let listed = self.refs.get(&self.refs_under(kind(tags)));
        let listed = listed.map_or(&[][..], Paged::rows);
        let default = self.default_head();
        let stands = self.card().is_some_and(|card| card.head.is_some());
        let first = (stands && !tags).then_some(&default);
        let rest = listed.iter().map(|info| &info.name);
        let rest = rest.filter(|name| first != Some(*name));
        let search = self.dropdown().map(|open| open.search.text());
        let needle = search.unwrap_or_default().trim().to_lowercase();
        let found = |name: &&Vec<u8>| ref_label(name).to_lowercase().contains(&needle);
        first
            .into_iter()
            .chain(rest)
            .filter(found)
            .cloned()
            .collect()
    }

    /// What `menu` lists: its open tab of branches or tags. A default head
    /// is a branch, so its Tags tab lists none (Expo hands its sheet the
    /// branches alone).
    pub(crate) fn menu_list(&self, menu: Menu) -> Vec<Vec<u8>> {
        match self.menu_lists(menu) {
            Some(tags) => self.menu_refs(tags),
            None => Vec::new(),
        }
    }

    fn menu_lists(&self, menu: Menu) -> Option<bool> {
        let tags = self.menu_offers_tags(menu) && self.menu_on_tags();
        (!tags || menu != Menu::Head).then_some(tags)
    }

    pub(crate) fn menu_query(&self) -> Option<Query> {
        let tags = self.menu_lists(self.menu()?)?;
        Some(self.refs_under(kind(tags)))
    }

    /// Whether `menu` offers tags beside branches: every ref sheet on the
    /// phone (Expo's `RefSheet` always has Branches | Tags), every
    /// dropdown on the desktop but the default head's.
    pub(crate) fn menu_offers_tags(&self, menu: Menu) -> bool {
        menu != Menu::Head || self.touch
    }

    /// The ref `menu` has picked: the one browsed, the default head (the
    /// desktop's settings form, the saved one on the phone), or the change
    /// form's source or target.
    pub(crate) fn menu_picked(&self, menu: Menu) -> Vec<u8> {
        let form = self.change_form();
        match menu {
            Menu::Ref => self.head_name(),
            Menu::Head if self.touch => self.default_head(),
            Menu::Head => self
                .repo()
                .map(|(info, _)| self.settings_asked(&info.repo.settings).head)
                .unwrap_or_default(),
            Menu::Source => form.map(|form| form.from.clone()).unwrap_or_default(),
            Menu::Target => form.map(|form| form.into.clone()).unwrap_or_default(),
        }
    }

    /// How a new change's source compares with its target, once a source
    /// is picked (`changes/new.tsx` `useCompare`).
    pub(crate) fn form_compare_query(&self) -> Option<Query> {
        let form = self.change_form()?;
        if form.edit.is_some() || form.from.is_empty() {
            return None;
        }
        Some(Query::Compare {
            repo: form.repo.clone(),
            from: Revision::Ref(form.from.clone()),
            into: Revision::Ref(form.into.clone()),
        })
    }

    pub(crate) fn form_standing(&self) -> Option<Standing> {
        let query = self.form_compare_query()?;
        Some(match self.stage(&query) {
            Stage::Loading => Standing::Comparing,
            Stage::Failed(refusal) => Standing::Said(design::sentence(refusal)),
            Stage::Ready(Reply::Compare { comparison, .. }) => {
                Standing::Said(words::compared(comparison))
            }
            Stage::Ready(_) => return None,
        })
    }

    /// The default head of the repo, or `refs/heads/main` before it lands.
    pub(crate) fn default_head(&self) -> Vec<u8> {
        self.repo()
            .map(|(info, _)| info.repo.settings.head.clone())
            .unwrap_or_else(|| b"refs/heads/main".to_vec())
    }

    /// The ref the reader is browsing.
    pub(crate) fn head_name(&self) -> Vec<u8> {
        self.nav.rev.clone().unwrap_or_else(|| self.default_head())
    }

    pub(crate) fn revision(&self) -> Revision {
        self.nav.revision(&self.default_head())
    }

    /// Whether the reader browses a branch. An edit goes onto one, or into a change of one; a tag and a
    /// commit stay what they are.
    pub(crate) fn browses_a_branch(&self) -> bool {
        self.head_name().starts_with(BRANCHES)
    }

    /// What the browsed ref points at, once refs have landed: a commit, or an annotated tag, which forge
    /// reads as the commit it names.
    pub(crate) fn head_oid(&self) -> Option<String> {
        let name = self.head_name();
        if !name.starts_with(b"refs/") {
            return Some(String::from_utf8_lossy(&name).into_owned());
        }
        match self.ready(&self.head_query()?)? {
            Reply::RefsNamed(found) => {
                let head = found.iter().find(|info| info.name == name);
                head.map(|info| info.target.clone())
            }
            _ => None,
        }
    }

    /// The ref the reader browses, where it was read that the repository holds none of that name. The
    /// default head is never one: with none there the repository holds no commit yet.
    pub(crate) fn lost_ref(&self) -> Option<Vec<u8>> {
        let name = self.head_name();
        let Some(Reply::RefsNamed(held)) = self.ready(&self.head_query()?) else {
            return None;
        };
        let is_held = held.iter().any(|info| info.name == name);
        (!is_held && name != self.default_head()).then_some(name)
    }

    /// The README of the root tree: `README.md` over any other `README*`.
    pub(crate) fn readme(&self) -> Option<(Vec<u8>, String)> {
        let Reply::Tree { page, .. } = self.ready(&self.tree_query(Vec::new())?)? else {
            return None;
        };
        page.items
            .iter()
            .filter(|entry| {
                entry.kind != forge_contract::EntryKind::Directory
                    && String::from_utf8_lossy(&entry.name)
                        .to_lowercase()
                        .starts_with("readme")
            })
            .min_by_key(|entry| !entry.name.eq_ignore_ascii_case(b"readme.md"))
            .map(|entry| (entry.name.clone(), entry.oid.clone()))
    }

    /// The log of the ref the reader browses.
    pub(crate) fn log_query(&self) -> Query {
        Query::Log {
            repo: self.repo_name(),
            from: self.revision(),
            exclude: None,
            page: SCREEN,
        }
    }

    /// The commit `oid` by itself: the first row of the history from it.
    pub(crate) fn commit_query(&self, oid: &str) -> Query {
        Query::Log {
            repo: self.repo_name(),
            from: Revision::Oid(oid.to_owned()),
            exclude: None,
            page: PageRequest::first(1),
        }
    }

    /// The log on screen: inside a change its own commits (what its target
    /// does not reach), else the history of the ref the reader browses.
    pub(crate) fn shown_log(&self) -> Option<Query> {
        match self.nav.change {
            Some(_) => {
                let (from, into) = self.endpoints()?;
                Some(crate::ui::commits::query(self, from, Some(into)))
            }
            None => Some(self.log_query()),
        }
    }

    /// The commit `oid`, once a log holds it: the one on screen, else the
    /// commit's own row.
    pub(crate) fn commit(&self, oid: &str) -> Option<CommitInfo> {
        self.shown_log()
            .into_iter()
            .chain([self.commit_query(oid)])
            .filter_map(|query| self.logs.get(&query))
            .find_map(|log| log.rows().iter().find(|commit| commit.oid == oid).cloned())
    }

    /// The open commit's diff against its first parent (the empty tree for
    /// a root commit), once the commit is known.
    pub(crate) fn commit_diff_query(&self, oid: &str) -> Option<Query> {
        Some(Query::Diff {
            repo: self.repo_name(),
            base: self.commit(oid)?.parents.first().cloned(),
            head: oid.to_owned(),
            path: None,
            page: PAGE,
        })
    }

    pub(crate) fn open_changes(&self) -> Option<u64> {
        let name = self.repo_name();
        let listed = || {
            let cards = self.cards.get(&crate::sync::repos_query())?;
            cards.rows().iter().find(|card| card.name == name)
        };
        let card = self.card().or_else(listed)?;
        Some(card.open_changes)
    }

    pub(crate) fn listed_changes(&self, query: &Query) -> &[ChangeSummary] {
        match query {
            Query::ReviewRequests { .. } => match self.ready(query) {
                Some(Reply::ReviewRequests { page, .. }) => &page.items,
                _ => &[],
            },
            _ => self.changes.get(query).map_or(&[], Paged::rows),
        }
    }

    pub(crate) fn changes_go_on(&self, query: &Query) -> bool {
        self.changes.get(query).is_some_and(Paged::goes_on)
    }

    /// The changes that wait on my judgment, across every repository: the
    /// Changes tab's judgment filter, and the repositories page's top
    /// section on the phone (board 20). Nobody (no account) has
    /// none to ask for.
    pub(crate) fn judgment_query(&self) -> Option<Query> {
        Some(Query::ReviewRequests {
            principal: self.me_principal()?,
            page: PAGE,
        })
    }

    pub(crate) fn change_query(&self) -> Option<Query> {
        Some(Query::Change {
            repo: self.nav.repo.clone()?,
            n: self.nav.change?,
            page: PAGE,
        })
    }

    pub(crate) fn change(&self) -> Option<OpenChange<'_>> {
        match self.ready(&self.change_query()?)? {
            Reply::Change {
                change,
                source_head,
                target_head,
                reviews,
                ..
            } => Some((change, source_head, target_head, reviews)),
            _ => None,
        }
    }

    pub(crate) fn endpoints(&self) -> Option<(Revision, Revision)> {
        let (change, source, target, _) = self.change()?;
        if change.state != ChangeState::Open {
            return Some((
                Revision::Oid(source.clone()?),
                Revision::Oid(target.clone()?),
            ));
        }
        Some((change.from.clone(), Revision::Ref(change.into.clone())))
    }

    pub(crate) fn compare_query(&self) -> Option<Query> {
        let (from, into) = self.endpoints()?;
        Some(Query::Compare {
            repo: self.nav.repo.clone()?,
            from,
            into,
        })
    }

    pub(crate) fn compare(&self) -> Option<&Comparison> {
        match self.ready(&self.compare_query()?)? {
            Reply::Compare { comparison, .. } => Some(comparison),
            _ => None,
        }
    }

    pub(crate) fn uncompared(&self) -> Option<Uncompared<'_>> {
        let (change, source, target, _) = self.change()?;
        if source.is_none() {
            let from = ref_label(&revision_name(&change.from));
            return Some(Uncompared::Gone(from));
        }
        if target.is_none() {
            return Some(Uncompared::Gone(ref_label(&change.into)));
        }
        let query = self.compare_query()?;
        match self.stage(&query) {
            Stage::Loading => Some(Uncompared::Reading),
            Stage::Failed(refusal) => Some(Uncompared::Refused(refusal)),
            Stage::Ready(_) => None,
        }
    }

    pub(crate) fn is_comparing(&self) -> bool {
        matches!(self.uncompared(), Some(Uncompared::Reading))
    }

    pub(crate) fn merge_query(&self) -> Option<Query> {
        Some(Query::MergeStanding {
            repo: self.nav.repo.clone()?,
            n: self.nav.change?,
        })
    }

    /// How forge says the open change merges: none until it answers, and an error where it
    /// refused or named a way this view cannot read.
    pub(crate) fn merge_standing(&self) -> Option<Result<MergeStanding, String>> {
        match self.stage(&self.merge_query()?) {
            Stage::Ready(Reply::MergeStanding(standing)) => Some(
                standing
                    .read()
                    .ok_or_else(|| say!(this_repository_merges_in_way).to_owned()),
            ),
            Stage::Failed(refusal) => Some(Err(design::sentence(refusal))),
            Stage::Ready(_) | Stage::Loading => None,
        }
    }

    /// What stands by Merge: what keeps the change from merging, and why it last left its line.
    pub(crate) fn merge_said(&self) -> Option<String> {
        let standing = match self.merge_standing()? {
            Ok(standing) => standing,
            Err(refusal) => return Some(refusal),
        };
        let why = match standing.way {
            MergeWay::Blocked { why } => Some(why),
            _ => None,
        };
        let left = standing.left.map(|left| words::left_its_line(&left));
        let said: Vec<String> = why.into_iter().chain(left).collect();
        (!said.is_empty()).then(|| said.join(". "))
    }

    pub(crate) fn merges_by_others(&self) -> Option<&'static str> {
        let merges = self.merge_standing()?.is_ok() & self.merge_said().is_none();
        let is_out_of_reach = merges & self.is_left_to_writers();
        is_out_of_reach.then_some(words::MERGED_BY_WRITERS.said())
    }

    /// The op a press of Merge sends: the one forge names, for a reader who may send it and has
    /// nothing on its way for this change.
    pub(crate) fn merge_op(&self) -> Option<Op> {
        let sending = self.change_scope().is_some_and(|scope| self.busy(&scope));
        if sending || !self.may_change_repo() {
            return None;
        }
        let repo = self.nav.repo.clone()?;
        let (open, ..) = self.change()?;
        let (n, into, from) = (open.n, open.into.clone(), open.from.clone());
        let change = Some(n);
        match self.merge_standing()?.ok()?.way {
            MergeWay::Merge {
                expected_into,
                expected_from,
                result,
            } => Some(Op::Merge {
                repo,
                into,
                from,
                expected_into,
                expected_from,
                result,
                change,
            }),
            MergeWay::SquashMerge {
                expected_into,
                expected_from,
            } => Some(Op::SquashMerge {
                repo,
                into,
                from,
                expected_into,
                expected_from,
                message: None,
                change,
            }),
            MergeWay::MergeAsk { expected_from } => Some(Op::MergeAsk {
                repo,
                n,
                expected_from,
            }),
            MergeWay::Waiting | MergeWay::Blocked { .. } => None,
        }
    }

    /// Whether a merge needs an approval here, once forge has said so.
    pub(crate) fn reviews_weigh(&self) -> Option<&'static str> {
        let standing = self.merge_standing()?.ok()?;
        Some(match standing.review_required {
            true => say!(required),
            false => say!(advisory),
        })
    }

    pub(crate) fn diff_query(&self) -> Option<Query> {
        let (_, source_head, _, _) = self.change()?;
        Some(Query::Diff {
            repo: self.nav.repo.clone()?,
            base: self.compare()?.base.clone(),
            head: source_head.clone()?,
            path: None,
            page: PAGE,
        })
    }

    pub(crate) fn own_head(&self) -> Option<&String> {
        let (change, source_head, _, _) = self.change()?;
        match &change.merged_heads {
            Some(heads) => Some(&heads.source),
            None => source_head.as_ref(),
        }
    }

    pub(crate) fn statuses_query(&self, commit: &str) -> Option<Query> {
        Some(Query::Statuses {
            repo: self.nav.repo.clone()?,
            commit: commit.to_owned(),
            page: PAGE,
        })
    }

    pub(crate) fn check_groups(&self) -> Vec<CheckGroup> {
        self.own_head()
            .map(|commit| CheckGroup {
                commit: commit.clone(),
            })
            .into_iter()
            .collect()
    }

    pub(crate) fn check_reads(&self) -> Vec<Query> {
        self.check_groups()
            .into_iter()
            .filter_map(|group| self.statuses_query(&group.commit))
            .collect()
    }

    /// The principals chat marks as the reader's own: at most one.
    pub(crate) fn viewer(&self) -> Vec<Principal> {
        self.me_principal().into_iter().collect()
    }

    pub(crate) fn names(&self) -> &Names {
        self.accounts.names()
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    pub(crate) fn principal_name(&self, principal: &Principal) -> String {
        self.names().member(principal)
    }

    pub(crate) fn people_sought(&self) -> Option<String> {
        if self.touch {
            let open = matches!(self.on_page.sheet, Some(Sheet::Grant | Sheet::Reviewers));
            return open.then(|| self.people_search.text().trim().to_owned());
        }
        let on_settings = self.nav.change.is_none() && self.nav.tab == RepoTab::Settings;
        if on_settings {
            return self.settings_form().and_then(SettingsForm::sought);
        }
        self.change_form().map(|_| String::new())
    }

    pub(crate) fn offered(&self) -> Vec<Principal> {
        let text = self.people_sought().unwrap_or_default();
        let found = self.people.finds(&text, self.names()).into_iter();
        let here = found.filter(|face| !matches!(face.kind, Kind::Foreign { .. }));
        here.map(|face| Principal::Account(face.number)).collect()
    }

    pub(crate) fn said(&self, row: &MsgRow) -> Vec<::markdown::Block> {
        if row.deleted {
            return ::markdown::parse(say!(message_deleted));
        }
        let mentions = conversations_contract::document::Mentions::NameOnly;
        conversations_contract::document::read(&row.blocks, self.names(), mentions)
    }

    /// What somebody wrote as markdown of a change or in a review of it.
    pub(crate) fn written(&self, words: &str) -> Vec<::markdown::Block> {
        let written = ::markdown::parse(words);
        let named = conversations_contract::document::mentions_named(&written, self.names());
        self.labelled(&named)
    }

    pub(crate) fn writer_face(&self, writer: &Writer) -> Wearer {
        match writer {
            Writer::Party(Party::Account(number)) => self.faces().of(*number),
            Writer::Party(Party::Program(program)) => Wearer::program(program.clone()),
            Writer::Party(Party::Vote) => Wearer::chain(),
            Writer::Party(Party::Group(_)) | Writer::Everyone => {
                Wearer::nobody(self.writer_name(writer))
            }
        }
    }

    pub(crate) fn talk(&self) -> Option<Talk> {
        let (change, ..) = self.change()?;
        Some(Talk {
            repo: self.nav.repo.clone()?,
            n: change.n,
        })
    }

    // The open change's conversation as its read stands: on every tab, since each counts its lines.
    pub(crate) fn talk_lines(&self) -> Option<&Paged<MsgRow, Forge>> {
        self.messages.get(&self.talk()?)
    }

    pub(crate) fn review(&self) -> Option<&state::ReviewSession> {
        self.reviews.get(&self.review_key()?)
    }

    /// The open change's review being written, to edit.
    pub(crate) fn review_mut(&mut self) -> Option<&mut state::ReviewSession> {
        let key = self.review_key()?;
        self.reviews.get_mut(&key)
    }

    pub(crate) fn pending_in(&self, scope: &Scope) -> Vec<&state::Pending> {
        let by = self.whose.account();
        let here = self.pending.iter().filter(|op| op.scope == *scope);
        here.filter(|op| op.by == by).collect()
    }

    /// Whether a write of `scope` is still on its way: a second built from
    /// what is on screen could land twice. One that did not land is not, so
    /// a refusal never holds the controls off.
    pub(crate) fn busy(&self, scope: &Scope) -> bool {
        self.pending_in(scope)
            .iter()
            .any(|op| op.progress == Progress::Submitting)
    }

    /// Whether the op a form went out as is still unanswered.
    pub(crate) fn sending(&self, sent: Option<u64>) -> bool {
        self.pending
            .iter()
            .any(|op| Some(op.id) == sent && op.progress == Progress::Submitting)
    }

    /// Where the open change's reply shows while it is on its way.
    pub(crate) fn reply_scope(&self) -> Option<Scope> {
        Some(Scope::Reply(self.open_change_key()?))
    }

    pub(crate) fn change_scope(&self) -> Option<Scope> {
        Some(Scope::Change(self.open_change_key()?))
    }

    pub(crate) fn changes_scope(&self) -> Scope {
        Scope::Changes(self.repo_name())
    }

    pub(crate) fn settings_form(&self) -> Option<&SettingsForm> {
        self.settings_forms.get(self.nav.repo.as_ref()?)
    }

    pub(crate) fn settings_form_mut(&mut self) -> &mut SettingsForm {
        self.settings_forms.entry(self.repo_name()).or_default()
    }

    pub(crate) fn settings_asked(&self, saved: &Settings) -> Settings {
        let form = self.settings_form();
        form.map_or_else(|| saved.clone(), |form| form.over(saved))
    }

    pub(crate) fn settings_scope(&self) -> Scope {
        Scope::Settings(self.repo_name())
    }

    // ------------------------------------------------------ the open change

    pub(crate) fn conversation(&self) -> Option<impl Iterator<Item = &MsgRow>> {
        let lines = self.talk_lines()?;
        (!lines.is_loading()).then(|| lines.rows().iter().rev())
    }

    pub(crate) fn began_earlier(&self) -> bool {
        self.talk_lines().is_some_and(Paged::goes_on)
    }

    pub(crate) fn is_forge_line(&self, row: &MsgRow) -> Option<bool> {
        let program = self.names().program(&row.author);
        if program.is_none() {
            return self.is_named(&row.author).then_some(false);
        }
        Some(program == Some(self.program()))
    }

    fn is_spoken_of(&self, row: &MsgRow) -> bool {
        row.reply_count > 0 || self.landed_on(row.seq).is_some()
    }

    pub(crate) fn line_of(&self, review: &Review) -> Option<&MsgRow> {
        let mut lines = self.conversation()?;
        lines.find(|row| review_told_by(row) == Some(review.id))
    }

    pub(crate) fn change_event(&self, row: &MsgRow) -> Option<ChangeEvent<'_>> {
        if !self.is_forge_line(row)? {
            return Some(ChangeEvent::Reply);
        }
        let (change, _, _, reviews) = self.change()?;
        if let Some(review) = reviews
            .items
            .iter()
            .find(|review| review_told_by(row) == Some(review.id))
        {
            return Some(ChangeEvent::Review(review));
        }
        let ended = match (change.state, &change.merge_oid) {
            (ChangeState::Merged, Some(oid)) => Some(ChangeEvent::Merged {
                by: change.merged_by.as_ref(),
                oid,
            }),
            (ChangeState::Closed, _) => Some(ChangeEvent::Closed {
                by: change.closed_by.as_ref(),
            }),
            _ => None,
        };
        if let Some(notice) = row.notice() {
            let event = match notice.group.split(' ').next() {
                Some("opened") => Some(ChangeEvent::Opened),
                Some("merged") => ended.filter(|event| matches!(event, ChangeEvent::Merged { .. })),
                Some("closed") => ended.filter(|event| matches!(event, ChangeEvent::Closed { .. })),
                _ => None,
            };
            return event.or_else(|| self.is_spoken_of(row).then_some(ChangeEvent::Told));
        }
        let mut lines = self.conversation()?.filter(|_| !self.began_earlier());
        let first = lines.find(|row| self.is_forge_line(row) == Some(true));
        if first.is_some_and(|first| first.seq == row.seq) {
            return Some(ChangeEvent::Opened);
        }
        // a line matching no review yet may be one still paging in
        if reviews.next.is_some() {
            return None;
        }
        ended
    }

    /// What a change tab holds, where the view has read it: the lines of
    /// the conversation, the commits the target lacks, the files the diff
    /// touches.
    pub(crate) fn change_tab_count(&self, tab: ChangeTab) -> Option<u64> {
        match tab {
            ChangeTab::Conversation => {
                let lines = self.talk_lines().filter(|lines| !lines.is_loading())?;
                (!lines.goes_on()).then(|| lines.rows().len() as u64)
            }
            ChangeTab::Commits => self.compare().map(|comparison| comparison.ahead),
            ChangeTab::Files => match self.ready(&self.diff_query()?)? {
                Reply::Diff { total_files, .. } => Some(*total_files),
                _ => None,
            },
        }
    }

    /// Who reviewed the open change and who is still asked ([`Standings`]).
    pub(crate) fn standings(&self) -> Option<Standings<'_>> {
        let (change, _, _, reviews) = self.change()?;
        let mut answered: Vec<Answered<'_>> = Vec::new();
        for review in &reviews.items {
            let said = Answered {
                who: &review.author,
                height: review.height,
                verdict: review.draft.verdict,
                outdated: self.outdated(&review.draft.commit_oid),
            };
            match answered.iter_mut().find(|held| *held.who == review.author) {
                Some(held) => *held = said,
                None => answered.push(said),
            }
        }
        let asked = change
            .reviewers
            .iter()
            .filter(|asked| !answered.iter().any(|held| held.who == *asked))
            .collect();
        Some(Standings { answered, asked })
    }

    /// Every published line comment of the open change, review by review.
    pub(crate) fn published_comments(&self) -> Vec<Published> {
        let Some((_, _, _, reviews)) = self.change() else {
            return Vec::new();
        };
        reviews
            .items
            .iter()
            .flat_map(|review| {
                let author = self.who_did(&review.author, Act::Reviewed(review.height));
                let outdated = self.outdated(&review.draft.commit_oid);
                review.draft.comments.iter().map(move |comment| Published {
                    anchor: (
                        comment.path.clone(),
                        comment.side == Side::New,
                        comment.line,
                    ),
                    author: author.clone(),
                    body: comment.body.clone(),
                    height: review.height,
                    outdated,
                })
            })
            .collect()
    }

    pub(crate) fn offers_review(&self) -> bool {
        let change = self.change().map(|(change, ..)| change);
        let is_open = change.is_some_and(|change| change.state == ChangeState::Open);
        !self.only_reads() & (is_open | self.review().is_some())
    }

    /// Whether a review can be pinned: the source head and the comparison
    /// are on screen (Expo `reviewStart`).
    pub(crate) fn reviewable(&self) -> bool {
        self.change().is_some_and(|(_, head, ..)| head.is_some()) && self.compare().is_some()
    }

    pub(crate) fn is_agent(&self, who: &Principal) -> bool {
        matches!(
            self.names().kind(who),
            Some(Kind::Program {
                category: identity_contract::Category::Agent,
                ..
            })
        )
    }

    // ------------------------------------------------------ refs

    /// How a ref stands against the browsed one: `browsing` for that ref
    /// itself, a tag nothing, a branch what [`words::compared`] says once
    /// compared.
    pub(crate) fn standing(&self, name: &[u8]) -> Option<String> {
        let head = self.head_name();
        if name == head {
            return Some(say!(browsing).to_owned());
        }
        if !name.starts_with(BRANCHES) {
            return None;
        }
        let into = Revision::Ref(head);
        let from = Revision::Ref(name.to_vec());
        self.data.iter().find_map(|(query, slot)| {
            let Query::Compares {
                into: against,
                from: asked,
                ..
            } = query
            else {
                return None;
            };
            if (*against != into) | !asked.contains(&from) {
                return None;
            }
            match &**slot {
                Loadable::Ready(reply) | Loadable::Reloading(reply, _) => {
                    let Reply::Compares { compared, .. } = &**reply else {
                        return None;
                    };
                    let answered = compared.iter().find(|item| item.from == from)?;
                    Some(match &answered.tally {
                        Tally::Counted(comparison) => words::compared(comparison),
                        Tally::Refused(why) => why.clone(),
                    })
                }
                Loadable::Failed(refusal) => Some(design::sentence(refusal)),
                _ => None,
            }
        })
    }

    pub(crate) fn awaits_standing(&self, name: &[u8], comparing: bool) -> bool {
        comparing && name.starts_with(BRANCHES) && self.standing(name).is_none()
    }

    pub(crate) fn comparing_refs(&self) -> bool {
        let mut asked = self.compares_queries().into_iter();
        asked.any(|query| matches!(self.stage(&query), Stage::Loading))
    }

    // Every branch listed but the browsed one against it: a page of them in a question, and where its
    // answer came to the first of them alone, the rest in the next.
    pub(crate) fn compares_queries(&self) -> Vec<Query> {
        let Some((_, bounds)) = self.repo() else {
            return Vec::new();
        };
        let head = self.head_name();
        let listed = self.refs.get(&self.refs_query());
        let listed = listed.map_or(&[][..], Paged::rows).iter();
        let branches = listed.filter(|info| info.name.starts_with(BRANCHES) && info.name != head);
        let branches: Vec<Revision> = branches
            .map(|info| Revision::Ref(info.name.clone()))
            .collect();
        let mut queries = Vec::new();
        for page in branches.chunks((bounds.page_size as usize).max(1)) {
            let mut from = page;
            while !from.is_empty() {
                let query = Query::Compares {
                    repo: self.repo_name(),
                    into: Revision::Ref(head.clone()),
                    from: from.to_vec(),
                };
                let answered = match self.ready(&query) {
                    Some(Reply::Compares { compared, .. }) if !compared.is_empty() => {
                        compared.len()
                    }
                    _ => from.len(),
                };
                from = &from[answered.min(from.len())..];
                queries.push(query);
            }
        }
        queries
    }

    /// What the open repository's settings forbid a push, once read.
    pub(crate) fn forbids(&self) -> Option<String> {
        let (info, _) = self.repo()?;
        let settings = &info.repo.settings;
        words::forbids(settings.allow_force, settings.allow_delete)
    }

    pub(crate) fn nav(&self) -> &Nav {
        &self.nav
    }
}

pub(crate) fn review_told_by(row: &MsgRow) -> Option<u64> {
    let notice = row.notice()?;
    let mut words = notice.group.split(' ');
    let tells_a_review = words.next() == Some("review");
    if !tells_a_review {
        return None;
    }
    words.next()?.parse().ok()
}
