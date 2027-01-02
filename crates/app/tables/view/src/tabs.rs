//! The tabs of a table's views, and which of them there is room for. The app alone knows how wide words
//! are, so each tab is drawn once more where nobody sees it and says how wide it came out.
use std::collections::BTreeMap;

use tables_contract::Drawn;
use view::prelude::*;

use crate::{Route, Tables};

#[derive(Default)]
pub(crate) struct Tabs {
    room: Option<Pixels>,
    /// By what was drawn to be measured, which is another thing once a view is called otherwise.
    wide: BTreeMap<String, Pixels>,
}

/// One way to look at the table: every row of it, or a saved view.
pub(crate) struct Tab {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) route: Route,
    /// None for a list, which most of them are.
    pub(crate) icon: Option<&'static str>,
}

impl Tabs {
    /// Whether that is news.
    pub(crate) fn has_room(&mut self, room: Pixels) -> bool {
        self.room.replace(room) != Some(room)
    }

    pub(crate) fn is_as_wide(&mut self, drawn: &str, wide: Pixels) -> bool {
        self.wide.insert(drawn.to_owned(), wide) != Some(wide)
    }

    pub(crate) fn is_measured(&self, drawn: &str) -> bool {
        self.wide.contains_key(drawn)
    }

    /// The places of those that stand in the room beside `always`, and beside `rest` where some do not:
    /// it opens the rest. All of them stand until it is heard how wide they are.
    pub(crate) fn shown(
        &self,
        drawn: &[String],
        open: usize,
        always: Pixels,
        rest: Pixels,
    ) -> Vec<usize> {
        let wide = drawn.iter().map(|drawn| self.wide.get(drawn).copied());
        let wide: Option<Vec<Pixels>> = wide.collect();
        match (self.room, wide) {
            (Some(room), Some(wide)) => fit(&wide, open, room - always, rest),
            _ => (0..drawn.len()).collect(),
        }
    }
}

/// Whole tabs from the first on, for as long as there is room, and always the one that is open.
pub(crate) fn fit(wide: &[Pixels], open: usize, room: Pixels, rest: Pixels) -> Vec<usize> {
    let all = wide.iter().fold(px(0.), |sum, wide| sum + *wide);
    if wide.is_empty() | (all <= room) {
        return (0..wide.len()).collect();
    }
    let mut used = rest + wide.get(open).copied().unwrap_or_default();
    let fits = |(place, width): &(usize, &Pixels)| {
        if *place != open {
            used += **width;
        }
        used <= room
    };
    let count = wide.iter().enumerate().take_while(fits).count();
    let last = (open >= count).then_some(open);
    (0..count).chain(last).collect()
}

impl Tables {
    pub(crate) fn views(&self) -> Vec<Tab> {
        let Some(table) = self.open.table() else {
            return Vec::new();
        };
        let whole = Tab {
            id: "table-view-all".to_owned(),
            name: say!(all_rows).to_owned(),
            route: Route::Table(table.table),
            icon: None,
        };
        let views = table.views.iter().map(|saved| Tab {
            id: format!("table-view-{}", saved.view),
            name: saved.name.clone(),
            route: Route::View(table.table, saved.view),
            icon: match saved.drawn.read() {
                Some(Drawn::Board) => Some("square-kanban"),
                Some(Drawn::Calendar { .. }) => Some("calendar"),
                Some(Drawn::Screen { .. }) => Some("layout-dashboard"),
                Some(Drawn::Rows) | None => None,
            },
        });
        std::iter::once(whole).chain(views).collect()
    }
}
