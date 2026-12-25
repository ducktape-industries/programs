//! What the search field suggests as it is typed: the accounts identity finds by name, the programs
//! and view-only entries whose names hold the text, the closest first, and the row the field's
//! arrows are on.
use std::ops::Range;

use identity_contract::{Face, name};
use view::accounts::{Found, Principal, Read};
use view::prelude::*;

use crate::{Explorer, Route};

pub(crate) const SUGGESTIONS: &str = "explorer-suggestions";

/// What a suggestion opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// an account, by its card's name
    Account,
    /// a program the programs role runs
    Program,
    /// a view-only entry the programs role lists
    View,
}

/// One row the search field suggests.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Suggestion {
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) route: Route,
}

/// How a name holds the typed text, the closest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Closeness {
    /// the name is the text
    Named,
    /// the name starts with it
    Starts,
    /// the text is inside the name
    Holds,
}

fn closeness(name: &str, text: &str) -> Option<Closeness> {
    let name = name.to_lowercase();
    if name == text {
        return Some(Closeness::Named);
    }
    if name.starts_with(text) {
        return Some(Closeness::Starts);
    }
    name.contains(text).then_some(Closeness::Holds)
}

fn account(face: &Face) -> Suggestion {
    Suggestion {
        kind: Kind::Account,
        name: face.name.clone(),
        route: Route::Account(face.number),
    }
}

fn numbered(text: &str) -> Option<u64> {
    text.strip_prefix('#')?.trim().parse().ok()
}

impl Explorer {
    pub(crate) fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.search.text().trim().to_owned();
        match text.is_empty() {
            true => self.found.close(),
            false => Found::look(
                self,
                &text,
                cx,
                |view| &mut view.found,
                |view| &mut view.accounts,
            ),
        }
        let to_open = self.here.entered.is_some() && !self.is_looking();
        if !to_open {
            return;
        }
        if self.here.entered.take() == Some(text) {
            self.search(cx);
        }
    }

    pub(crate) fn is_looking(&self) -> bool {
        let text = self.search.text();
        let text = text.trim();
        let names = self.accounts.names();
        let coming = numbered(text).is_some_and(|number| names.read(number) == Read::Coming);
        coming || !self.found.is_of(text)
    }

    pub(crate) fn show_suggestions(&self, rows: Range<usize>) {
        let is_news = self.has_more_past(rows.end);
        self.suggestions_in_sight.note(|end| {
            *end = rows.end;
            is_news
        });
    }

    pub(crate) fn read_more_suggestions(&mut self, shown: usize, cx: &mut Context<Self>) {
        if self.has_more_past(shown) {
            Found::show_more(self, cx, |view| &mut view.found, |view| &mut view.accounts);
        }
    }

    fn has_more_past(&self, shown: usize) -> bool {
        let is_at_the_end = shown >= self.suggestions().len();
        is_at_the_end && self.found.goes_on() && !self.is_looking()
    }

    pub(crate) fn suggestions(&self) -> Vec<Suggestion> {
        let text = self.search.text().trim().to_lowercase();
        if text.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(Closeness, Suggestion)> = Vec::new();
        let starts = name::key(&text);
        for face in self.found.faces() {
            if name::has_a_word(&name::key(&face.name), &starts) {
                let near = closeness(&face.name, &text).unwrap_or(Closeness::Holds);
                found.push((near, account(face)));
            }
        }
        let network = self.network.ready();
        let programs = network
            .iter()
            .flat_map(|network| &network.programs)
            .map(|entry| (Kind::Program, &entry.program));
        let views = network
            .iter()
            .flat_map(|network| &network.views)
            .map(|listed| (Kind::View, &listed.name));
        for (kind, name) in programs.chain(views) {
            if let Some(near) = closeness(name, &text) {
                let suggestion = Suggestion {
                    kind,
                    name: name.clone(),
                    route: Route::Program(name.clone()),
                };
                found.push((near, suggestion));
            }
        }
        found.sort_by_key(|(near, suggestion)| (*near, suggestion.kind));
        let names = self.accounts.names();
        let numbered = numbered(&text).map(Principal::Account);
        let numbered = numbered.and_then(|number| names.face(&number)).map(account);
        let mut suggestions: Vec<Suggestion> = numbered.into_iter().collect();
        let rest: Vec<Suggestion> = found
            .into_iter()
            .map(|(_, suggestion)| suggestion)
            .filter(|suggestion| !suggestions.contains(suggestion))
            .collect();
        suggestions.extend(rest);
        suggestions
    }

    pub(crate) fn walked_to(&self) -> Option<Suggestion> {
        match self.here.cursor {
            Some((SUGGESTIONS, row)) => self.suggestions().into_iter().nth(row),
            _ => None,
        }
    }

    pub(crate) fn told_of_suggestions(&self) -> Option<design::Said> {
        let count = self.suggestions().len() as u64;
        (count > 0)
            .then(|| design::Said::polite(design::plural(count, "suggestion", "suggestions")))
    }

    pub(crate) fn walk_suggestions(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(last) = self.suggestions().len().checked_sub(1) else {
            return;
        };
        let row = match self.here.cursor {
            Some((SUGGESTIONS, row)) => row.min(last),
            _ => 0,
        };
        let row = match forward {
            true => (row + 1).min(last),
            false => row.saturating_sub(1),
        };
        self.here.cursor = Some((SUGGESTIONS, row));
        self.suggested.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }
}
