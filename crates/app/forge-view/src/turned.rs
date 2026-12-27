//! Where the keys go when a press leaves the page it was made on: into the page it opened, and from
//! there back to the row it was made at. They wait for what that page reads, and stay where they are
//! when it could not be read or the person went on meanwhile. A phone's pages keep their own.
use view::Paged;
use view::prelude::*;

use crate::Stage;
use crate::state::{Forge, RepoTab};
use crate::sync::repos_query;
use crate::ui::{changes, diff, repos};
use forge_contract::{Query, Reply};

/// Which way the press that moved the reader took them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turned {
    Into,
    Back,
    Lines,
    Code,
    Files,
}

/// Why the keys have nowhere to go: the page is still read, or it holds nothing to stand on.
enum Without {
    Yet,
    End,
}

type Goes = Result<&'static str, Without>;

impl Forge {
    pub(crate) fn turns(&mut self, turned: Turned, cx: &mut Context<Self>) {
        match self.touch {
            true => self.turned.end(),
            false => self.turned.owe(turned),
        }
        cx.notify();
    }

    pub(crate) fn follow_the_turn(&mut self, window: &mut Window) {
        let Some(turned) = self.turned.to() else {
            return;
        };
        if !self.is_page_read() {
            return;
        }
        let goes = match turned {
            Turned::Into => self.entrance(),
            Turned::Back => self.row_left(),
            Turned::Lines => self.lines_opened(),
            Turned::Code => self.code_opened(),
            Turned::Files => self.files_opened(),
        };
        match goes {
            Err(Without::Yet) => return,
            Err(Without::End) => {}
            Ok(target) => window.focus(crate::id(target)),
        }
        self.turned.end();
    }

    fn entrance(&self) -> Goes {
        if self.is_absent() {
            return Ok("forge-absent-list");
        }
        if self.nav.commit.is_some() {
            return Ok("forge-commit-close");
        }
        match self.change_query() {
            None => Ok("forge-tab-list"),
            Some(query) => self.landed(&query).map(|_| "forge-change-back"),
        }
    }

    fn row_left(&mut self) -> Goes {
        let left = self.left.clone();
        let repo = left.repo.ok_or(Without::End)?;
        if self.nav.repo.is_none() {
            return self.row_of_repo(repo);
        }
        if self.nav.repo != Some(repo) {
            return Err(Without::End);
        }
        if let (Some(oid), true) = (left.commit, self.nav.commit.is_none()) {
            return self.row_of_commit(&oid);
        }
        match (left.change, self.nav.change) {
            (Some(n), None) => self.row_of_change(n),
            _ => Err(Without::End),
        }
    }

    fn row_of_repo(&mut self, name: String) -> Goes {
        let cards = read(self.cards.get(&repos_query()))?;
        let rows = repos::listed(self, cards);
        if rows.is_empty() {
            return Err(Without::End);
        }
        self.on_page.repos_cursor = Some((name, 0));
        Ok("forge-repos-list")
    }

    fn row_of_commit(&mut self, oid: &str) -> Goes {
        let (list, shown) = match (self.nav.change, self.nav.tab) {
            (Some(_), _) => ("forge-change-log-list", true),
            (None, tab) => ("forge-log-list", tab == RepoTab::Commits),
        };
        let query = self.shown_log().filter(|_| shown).ok_or(Without::End)?;
        let rows = read(self.logs.get(&query))?.rows();
        let at = rows.iter().position(|commit| commit.oid == oid);
        let is_empty = rows.is_empty();
        self.stands_at(list, at, is_empty)
    }

    fn row_of_change(&mut self, n: u64) -> Goes {
        if self.nav.tab != RepoTab::Changes {
            return Ok("forge-tab-list");
        }
        let query = self.changes_query(&self.repo_name()).ok_or(Without::End)?;
        match &query {
            Query::ReviewRequests { .. } => self.landed(&query).map(drop)?,
            _ => read(self.changes.get(&query)).map(drop)?,
        }
        let listed = self.listed_changes(&query);
        let shown = changes::shown(self, &query);
        let at = shown.iter().position(|at| listed[*at].n == n);
        self.stands_at(changes::LIST, at, shown.is_empty())
    }

    fn lines_opened(&self) -> Goes {
        let query = self.diff_query().ok_or(Without::Yet)?;
        let Reply::Diff { page, .. } = self.landed(&query)? else {
            return Err(Without::End);
        };
        let open = self.nav.diff_path.as_ref();
        let has_lines = page
            .items
            .iter()
            .filter(|file| crate::select::path_of(file).as_ref() == open)
            .any(|file| !file.hunks.is_empty());
        let reads_on = crate::select::reads_on(page, open.map(Vec::as_slice));
        match (has_lines, reads_on) {
            (true, _) => Ok(diff::LINES_OF_CHANGE),
            (false, true) => Err(Without::Yet),
            (false, false) => Err(Without::End),
        }
    }

    fn code_opened(&self) -> Goes {
        let looks_up = self.editor().is_some_and(|editor| editor.follow_when_found);
        if looks_up {
            return Err(Without::Yet);
        }
        let query = self.open_blob_query().ok_or(Without::End)?;
        self.landed(&query)?;
        match self.draws_lines() {
            true => Ok("forge-code-lines"),
            false => Err(Without::End),
        }
    }

    fn files_opened(&self) -> Goes {
        let query = self.tree_query(Vec::new()).ok_or(Without::Yet)?;
        self.landed(&query)?;
        match self.tree_rows().is_empty() {
            true => Err(Without::End),
            false => Ok("forge-tree-rows"),
        }
    }

    pub(crate) fn settle_choices(&mut self, window: &mut Window) {
        let opens = self.editor().is_some_and(|editor| editor.choices.is_some());
        let moves = (opens != self.choosing) & !self.touch;
        self.choosing = opens;
        match (moves, opens) {
            (false, _) => {}
            (true, true) => {
                self.turned.end();
                window.focus(crate::id("forge-definitions"));
            }
            (true, false) if self.turned.to().is_none() => self.turned.owe(Turned::Code),
            (true, false) => {}
        }
    }

    fn stands_at(&mut self, list: &'static str, at: Option<usize>, is_empty: bool) -> Goes {
        self.on_page.stood = at.map(|at| (list, at));
        match is_empty {
            true => Err(Without::End),
            false => Ok(list),
        }
    }

    fn landed(&self, query: &Query) -> Result<&Reply, Without> {
        match self.stage(query) {
            Stage::Loading => Err(Without::Yet),
            Stage::Failed(_) => Err(Without::End),
            Stage::Ready(reply) => Ok(reply),
        }
    }
}

fn read<T>(list: Option<&Paged<T, Forge>>) -> Result<&Paged<T, Forge>, Without> {
    let list = list.filter(|list| !list.is_loading()).ok_or(Without::Yet)?;
    match list.failed() {
        Some(_) => Err(Without::End),
        None => Ok(list),
    }
}
