//! The rows under the address bar while an address is typed: what is typed, opened or searched,
//! then the open tabs, the bookmarks and the pages visited that hold it.
use crate::*;

/// One row offered for what is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Suggestion {
    /// What is typed, opened as the address bar reads it.
    Typed(String),
    /// An open tab, by its id, shown in its place.
    Tab(u64, Visit),
    /// A bookmark.
    Marked(Visit),
    /// A page visited.
    Visited(Visit),
}

impl Suggestion {
    fn visit(&self) -> Option<&Visit> {
        match self {
            Suggestion::Typed(_) => None,
            Suggestion::Tab(_, visit) | Suggestion::Marked(visit) | Suggestion::Visited(visit) => {
                Some(visit)
            }
        }
    }
}

fn holds(visit: &Visit, typed: &str) -> bool {
    let in_url = visit.url.to_lowercase().contains(typed);
    in_url || visit.title.to_lowercase().contains(typed)
}

impl Browser {
    pub(crate) fn suggesting(&self) -> bool {
        self.typed && !self.address.text().trim().is_empty()
    }

    pub(crate) fn suggestions(&self) -> Vec<Suggestion> {
        let typed = self.address.text().trim().to_owned();
        if !self.suggesting() {
            return Vec::new();
        }
        let lower = typed.to_lowercase();
        let tabs = (self.tabs.iter().enumerate())
            .filter(|(at, tab)| *at != self.at && !tab.url.is_empty())
            .map(|(_, tab)| {
                let visit = Visit {
                    url: tab.url.clone(),
                    title: tab.title.clone(),
                };
                Suggestion::Tab(tab.id, visit)
            });
        let marked = self.marks.pinned().map(|bookmark| {
            Suggestion::Marked(Visit {
                url: bookmark.url.clone(),
                title: bookmark.title.clone(),
            })
        });
        let visited = self.recent.iter().cloned().map(Suggestion::Visited);
        let elsewhere = (self.synced.iter())
            .flat_map(|shared| shared.tabs.iter().chain(&shared.recent))
            .cloned()
            .map(Suggestion::Visited);
        let mut rows = vec![Suggestion::Typed(typed)];
        for row in tabs.chain(marked).chain(visited).chain(elsewhere) {
            let Some(visit) = row.visit() else {
                continue;
            };
            let seen = rows
                .iter()
                .any(|shown| shown.visit().is_some_and(|shown| shown.url == visit.url));
            let new_and_holding = !seen && holds(visit, &lower);
            if new_and_holding {
                rows.push(row);
            }
        }
        rows
    }

    pub(crate) fn suggest_step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.suggestions().len();
        if count == 0 {
            return;
        }
        self.suggested = Some(match (self.suggested, down) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        });
        cx.notify();
    }

    pub(crate) fn take(&mut self, suggestion: Suggestion, cx: &mut Context<Self>) {
        self.suggested = None;
        match suggestion {
            Suggestion::Typed(typed) => self.open_typed(&typed, cx),
            Suggestion::Tab(id, _) => self.pick(id, cx),
            Suggestion::Marked(visit) | Suggestion::Visited(visit) => {
                self.open_typed(&visit.url, cx)
            }
        }
    }

    pub(crate) fn unsuggest(&mut self, cx: &mut Context<Self>) {
        let url = self.shown().map(|tab| tab.url.clone()).unwrap_or_default();
        self.suggested = None;
        self.show_address(&url);
        cx.notify();
    }

    pub(crate) fn suggestion_list(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rows: Vec<Stateful<Div>> = (self.suggestions().into_iter().enumerate())
            .map(|(index, suggestion)| {
                let active = self.suggested == Some(index);
                let (glyph, title, caption) = match &suggestion {
                    Suggestion::Typed(typed) => match classify(typed) {
                        Address::Open(url) if url == search(typed) => {
                            ("search", format!("Search Google for {typed}"), None)
                        }
                        _ => ("globe", typed.clone(), None),
                    },
                    Suggestion::Tab(_, visit) => ("layers", label_of(visit), Some("Open tab")),
                    Suggestion::Marked(visit) => ("star", label_of(visit), None),
                    Suggestion::Visited(visit) => ("clock", label_of(visit), None),
                };
                let caption = match (caption, suggestion.visit()) {
                    (Some(said), Some(visit)) => format!("{said} · {}", visit.url),
                    (None, Some(visit)) => visit.url.clone(),
                    _ => String::new(),
                };
                let take = cx.listener(move |view: &mut Browser, _: &ClickEvent, _, cx| {
                    view.take(suggestion.clone(), cx)
                });
                let words = design::row_words(design::row_title(title.clone(), ladder, theme))
                    .when(!caption.is_empty(), |words| {
                        words.child(design::row_caption(caption, ladder, theme))
                    });
                design::row(
                    SharedString::from(format!("suggested-{index}")),
                    ladder,
                    theme,
                )
                .min_h(ladder.row_tall)
                .role(Role::Button)
                .aria_label(title)
                .focusable()
                .cursor_pointer()
                .when(active, |row| row.bg(theme.surface_raised))
                .on_click(take)
                .child(design::lead(
                    design::icon(glyph, ladder.icon_row).text_color(theme.muted),
                ))
                .child(words)
            })
            .collect();
        div().id("suggestions").children(rows)
    }
}

fn label_of(visit: &Visit) -> String {
    match visit.title.is_empty() {
        true => visit.url.clone(),
        false => visit.title.clone(),
    }
}
