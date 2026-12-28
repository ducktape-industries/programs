//! What each place of the screen shows, by name, and whether all it opens with is read. Until it is,
//! what stood there stays (`Context::until_read`) and the keys wait to follow into it (`turned.rs`).
use view::Paged;

use crate::Stage;
use crate::state::{ChangeTab, Forge, RepoTab, change_key};
use forge_contract::{Principal, Query};

fn has_landed<T: PartialEq + Clone + 'static>(list: Option<&Paged<T, Forge>>) -> bool {
    list.is_some_and(|list| !list.is_loading())
}

impl Forge {
    pub(crate) fn page_that_stands(&self) -> String {
        match (&self.nav.repo, self.nav.change) {
            (None, _) => "repositories".to_owned(),
            (Some(repo), None) => format!("repository {repo}"),
            (Some(repo), Some(n)) => format!("change {}", change_key(repo, n)),
        }
    }

    /// A branch is a page of its own on the tabs that show what it holds. Refs lists the same refs
    /// whichever is browsed.
    pub(crate) fn tab_that_stands(&self) -> String {
        let (tab, lists_commits) = match self.nav.change {
            Some(_) => {
                let tab = self.nav.change_tab;
                (tab.slug(), tab == ChangeTab::Commits)
            }
            None => (self.nav.tab.slug(), self.nav.tab == RepoTab::Commits),
        };
        if let Some(oid) = self.nav.commit.as_ref().filter(|_| lists_commits) {
            return format!("commit {oid}");
        }
        let of_a_branch = matches!(
            self.nav.tab,
            RepoTab::Readme | RepoTab::Code | RepoTab::Commits
        );
        match of_a_branch && self.nav.change.is_none() {
            true => format!("{tab} {}", String::from_utf8_lossy(&self.head_name())),
            false => tab.to_owned(),
        }
    }

    pub(crate) fn file_that_stands(&self) -> String {
        let open = self.nav.blob.as_ref();
        open.map_or_else(
            || "no file".to_owned(),
            |(path, _)| format!("file {}", String::from_utf8_lossy(path)),
        )
    }

    pub(crate) fn is_page_read(&self) -> bool {
        self.is_landed() && self.is_page_read_around_the_landing()
    }

    fn is_landed(&self) -> bool {
        self.talk().is_none() || self.on_page.landing.is_none()
    }

    /// Whether all that the page asked for now opens with is read, refused or not. How far one
    /// branch is from another is said on a row that stands, so nothing waits for it.
    pub(crate) fn is_page_read_around_the_landing(&self) -> bool {
        let is_said_on_a_row = |query: &Query| matches!(query, Query::Compares { .. });
        let needed = self.needed();
        let mut opens_with = needed.iter().filter(|query| !is_said_on_a_row(query));
        opens_with.all(|query| self.is_settled(query))
            && self.is_talk_read()
            && self.is_ci_read()
            && self.are_authors_read()
            && self.are_writers_read()
    }

    fn is_settled(&self, query: &Query) -> bool {
        match query {
            Query::Log { .. } => has_landed(self.logs.get(query)),
            Query::RepoCards { .. } => has_landed(self.cards.get(query)),
            Query::RefsUnder { .. } => has_landed(self.refs.get(query)),
            Query::ChangesListed { .. } => has_landed(self.changes.get(query)),
            _ => !matches!(self.stage(query), Stage::Loading),
        }
    }

    fn is_talk_read(&self) -> bool {
        let Some(talk) = self.talk() else {
            return true;
        };
        let lines = self.messages.get(&talk);
        let lines = lines.filter(|lines| !lines.is_loading());
        lines.is_some_and(|lines| self.are_named(lines.rows().iter().map(|line| &line.author)))
    }

    /// A change's row takes a line more once its author's name comes to it.
    fn are_authors_read(&self) -> bool {
        let lists_changes = self.nav.change.is_none() && self.nav.tab == RepoTab::Changes;
        let listed = self.nav.repo.as_ref().filter(|_| lists_changes);
        let Some(query) = listed.and_then(|repo| self.changes_query(repo)) else {
            return true;
        };
        let listed = self.listed_changes(&query);
        self.are_named(listed.iter().map(|change| &change.author))
    }

    fn are_writers_read(&self) -> bool {
        let nav = &self.nav;
        let is_listed = nav.change.is_none() && nav.tab == RepoTab::Settings;
        nav.repo.is_none() || !is_listed || !matches!(self.writers_stage(), Stage::Loading)
    }

    /// Looks at every one, since a name looked for and not read is asked for: they come together.
    pub(crate) fn are_named<'a>(&self, all: impl Iterator<Item = &'a Principal>) -> bool {
        let unnamed = all.filter(|who| !self.is_named(who));
        unnamed.count() == 0
    }

    pub(crate) fn is_named(&self, who: &Principal) -> bool {
        let is_known = |number| self.names().called_or_number(number).is_some();
        who.account().is_none_or(is_known) || self.accounts.refused().is_some()
    }
}
