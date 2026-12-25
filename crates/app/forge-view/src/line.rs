//! The merge line the open change waits in, as its page shows it: the changes front first, and the
//! one that merged last while the page stood open. A change gone from the line is asked for its own
//! state, and until that answer the line stands as it was: only a merged one goes in.
use forge_contract::{ChangeState, CheckState, PageRequest, Query, Reply, StagedMerge};
use view::prelude::*;

use crate::Forge;
use crate::api::Ask;
use crate::queries::PAGE;
use crate::select::standing_checks;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub n: u64,
    pub title: String,
}

#[derive(Default)]
pub(crate) struct Line {
    of: Option<(Query, u64)>,
    went: Option<u64>,
    asked: Option<(u64, Task<()>)>,
    became: Option<(u64, bool)>,
    pub passed: f32,
    pub waiting: Vec<Waiting>,
    pub landed: Option<Waiting>,
    pub lands: design::Once<u64>,
}

impl Line {
    fn holds(&self, n: u64) -> bool {
        self.waiting
            .iter()
            .chain(&self.landed)
            .any(|change| change.n == n)
    }
}

/// Where the open change is: so many changes merge before it, or it has merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Behind(usize),
    Merged,
}

fn change_alone(repo: String, n: u64) -> Query {
    let page = PageRequest::first(1);
    Query::Change { repo, n, page }
}

impl Forge {
    fn line_query(&self) -> Option<Query> {
        let (change, ..) = self.change()?;
        let repo = self.nav.repo.clone()?;
        let follows = change.state == ChangeState::Open || self.line.holds(change.n);
        follows.then(|| Query::MergeLine {
            repo,
            into: change.into.clone(),
            page: PAGE,
        })
    }

    pub(crate) fn is_line_read(&self) -> bool {
        self.line_query()
            .is_none_or(|query| self.ready(&query).is_some())
    }

    pub(crate) fn ask_what_became_of_it(&mut self, cx: &mut Context<Self>) {
        let asked = self.line.asked.as_ref().map(|(n, _)| *n);
        let went = self.line.went.filter(|went| asked != Some(*went));
        let (Some(n), Some(repo)) = (went, self.nav.repo.clone()) else {
            return;
        };
        let state = cx.host().ask::<Ask>(change_alone(repo, n));
        let hears = cx.land(state, move |forge, answered, cx| {
            let is_merged = match answered {
                Ok(Reply::Change { change, .. }) => change.state == ChangeState::Merged,
                _ => false,
            };
            forge.line.became = Some((n, is_merged));
            forge.sync(cx);
            cx.notify();
        });
        self.line.asked = Some((n, hears));
    }

    fn staged_merge(&self) -> Option<&StagedMerge> {
        match self.ready(&self.line_query()?)? {
            Reply::MergeLine { staged, .. } => staged.as_ref(),
            _ => None,
        }
    }

    fn front_checks(&self) -> Option<Query> {
        self.turn()?;
        self.statuses_query(&self.staged_merge()?.commit)
    }

    pub(crate) fn line_reads(&self) -> Vec<Query> {
        let line = self.line_query().into_iter();
        let repo = self.nav.repo.iter();
        let titles = repo.flat_map(|repo| {
            let waiting = self.line.waiting.iter();
            waiting.map(|change| change_alone(repo.clone(), change.n))
        });
        line.chain(self.front_checks()).chain(titles).collect()
    }

    pub(crate) fn turn(&self) -> Option<Turn> {
        let n = self.nav.change?;
        let ahead = self.line.waiting.iter().position(|change| change.n == n);
        let landed = self.line.landed.as_ref().filter(|landed| landed.n == n);
        ahead.map(Turn::Behind).or(landed.map(|_| Turn::Merged))
    }

    fn front_passed(&self) -> f32 {
        let front = self.line.waiting.first().map(|front| front.n);
        let staged = self.staged_merge().map(|staged| staged.n);
        let checks = self
            .front_checks()
            .filter(|_| staged == front)
            .and_then(|query| self.ready(&query));
        let Some(Reply::Statuses { page, .. }) = checks else {
            return 0.;
        };
        let checks = standing_checks(&page.items);
        let passed = checks
            .iter()
            .filter(|check| check.state == CheckState::Passed);
        passed.count() as f32 / checks.len().max(1) as f32
    }

    pub(crate) fn settle_line(&mut self) {
        let Some(of) = self.line_query().zip(self.nav.change) else {
            self.line = Line::default();
            return;
        };
        if self.line.of.as_ref() != Some(&of) {
            self.line = Line {
                of: Some(of.clone()),
                ..Line::default()
            };
        }
        let (query, mine) = of;
        let Some(Reply::MergeLine { page, .. }) = self.ready(&query) else {
            return;
        };
        let stand: Vec<u64> = page.items.iter().map(|waiting| waiting.n).collect();
        let mut gone = (self.line.waiting.iter()).filter(|change| !stand.contains(&change.n));
        let first = gone.next().cloned();
        let went = gone.find(|change| change.n == mine).cloned().or(first);
        let merged = match went.as_ref().map(|went| self.has_merged(went.n)) {
            Some(None) => {
                self.line.went = went.map(|went| went.n);
                return;
            }
            Some(Some(true)) => went,
            _ => None,
        };
        let mine_is_in = self.turn() == Some(Turn::Merged);
        let waiting = stand.into_iter().map(|n| self.waiting(n)).collect();
        self.line.went = None;
        self.line.asked = None;
        self.line.became = None;
        self.line.waiting = waiting;
        self.line.passed = self.front_passed();
        if let Some(merged) = merged.filter(|_| !mine_is_in) {
            self.line.landed = Some(merged);
        }
    }

    fn has_merged(&self, n: u64) -> Option<bool> {
        let (of, is_merged) = self.line.became?;
        (of == n).then_some(is_merged)
    }

    fn waiting(&self, n: u64) -> Waiting {
        let asked = self.nav.repo.clone().map(|repo| change_alone(repo, n));
        let read = match asked.and_then(|query| self.ready(&query)) {
            Some(Reply::Change { change, .. }) => Some(change.title.clone()),
            _ => None,
        };
        let known = || self.line.waiting.iter().find(|change| change.n == n);
        let title = read.or_else(|| known().map(|change| change.title.clone()));
        Waiting {
            n,
            title: title.unwrap_or_default(),
        }
    }
}
