//! What the search field suggests as it is typed: the loaded accounts, programs and view-only
//! entries whose names hold the text, the closest first, and the row the field's arrows are on.
use view::prelude::{Context, ScrollStrategy};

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

impl Explorer {
    pub(crate) fn suggestions(&self) -> Vec<Suggestion> {
        let text = self.search.text().trim().to_lowercase();
        if text.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(Closeness, Suggestion)> = Vec::new();
        for account in self.account_list() {
            if let Some(near) = closeness(&account.card.name, &text) {
                let suggestion = Suggestion {
                    kind: Kind::Account,
                    name: account.card.name.clone(),
                    route: Route::Account(account.number),
                };
                found.push((near, suggestion));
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
        let numbered = text
            .strip_prefix('#')
            .and_then(|number| number.trim().parse::<u64>().ok())
            .and_then(|number| self.account(number))
            .map(|account| Suggestion {
                kind: Kind::Account,
                name: account.card.name.clone(),
                route: Route::Account(account.number),
            });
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
        match self.cursor {
            Some((SUGGESTIONS, row)) => self.suggestions().into_iter().nth(row),
            _ => None,
        }
    }

    pub(crate) fn walk_suggestions(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(last) = self.suggestions().len().checked_sub(1) else {
            return;
        };
        let row = match self.cursor {
            Some((SUGGESTIONS, row)) => row.min(last),
            _ => 0,
        };
        let row = match forward {
            true => (row + 1).min(last),
            false => row.saturating_sub(1),
        };
        self.cursor = Some((SUGGESTIONS, row));
        self.suggested.scroll_to_item(row, ScrollStrategy::Nearest);
        cx.notify();
    }
}
