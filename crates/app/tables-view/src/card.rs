//! A row, a saved view or a table in the card of its link, whose own line says what it is called: what the
//! row's cells say and who changed them last, the screen that a view draws, or the first rows.
use std::collections::BTreeMap;

use tables_contract::{Column, Found, PageRequest, RowWhole, ask};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Given, Linked, Stateful, fitted};

use crate::arranged::answered;
use crate::ui::dots::dot;
use crate::ui::in_words;
use crate::{Route, Tables};

/// How many rows of a table, and cells of a row, a card shows.
const SHOWN: usize = 6;

/// What a link's card shows, where one frames this.
#[derive(Default)]
pub(crate) struct InItsCard {
    is_framed: bool,
    is_heard: bool,
    /// The route it was read for, and whether it draws a screen.
    of: Option<(Route, bool)>,
    row: Reread<Option<RowWhole>>,
    /// What the row said last, and when somebody else changed what it says now in some columns.
    said: Vec<(String, String)>,
    lit: BTreeMap<String, u64>,
    rows: Reread<Option<Found>>,
    opens: view::CardOpens,
}

impl InItsCard {
    /// Whether the host has said that nothing frames this.
    pub(crate) fn is_a_page(&self) -> bool {
        self.is_heard & !self.is_framed
    }
}

impl Tables {
    pub(crate) fn hears_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|view, framing, cx| {
            match framing {
                Ok(framing) => view.card.is_framed = Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what frames this", &refused),
            }
            view.card.is_heard = true;
            if view.card.is_a_page() {
                view.reads_as_a_page(cx);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        if !self.card.is_framed {
            return;
        }
        let head = &self.open.head;
        let knows_the_columns = head.ready().is_some() | head.failed().is_some();
        let is_read = self.card.of == Some((self.route, self.is_a_screen()));
        let is_a_view = matches!(self.route, Route::View(..));
        let waits_for_how_it_is_drawn = is_a_view & !knows_the_columns;
        if !is_read & !waits_for_how_it_is_drawn {
            self.reads_the_card(cx);
        }
        let linked = match self.route {
            Route::List => return,
            Route::Row(..) => match (self.card.row.ready(), self.card.row.failed()) {
                (Some(Some(_)), _) => Linked::Read,
                (Some(None), _) | (None, Some(_)) => Linked::Missing,
                (None, None) => Linked::ToBeRead,
            },
            _ if self.is_a_screen() => {
                match (self.open.screen.ready(), self.open.screen.failed()) {
                    (Some(Some(_)), _) => Linked::Read,
                    (Some(None), _) | (None, Some(_)) => Linked::Missing,
                    (None, None) => Linked::ToBeRead,
                }
            }
            _ => match (self.card.rows.ready(), self.card.rows.failed()) {
                (Some(Some(_)), _) => Linked::Read,
                (Some(None), _) | (None, Some(_)) => Linked::Missing,
                (None, None) => Linked::ToBeRead,
            },
        };
        let linked = match linked {
            Linked::Read if !knows_the_columns => Linked::ToBeRead,
            linked => linked,
        };
        (self.card.opens).settle(linked, |view: &mut Self| Some(&mut view.card.opens), cx);
    }

    /// Whether the view of the link draws a screen somebody made, which its card then shows.
    fn is_a_screen(&self) -> bool {
        matches!(self.route, Route::View(..)) & !self.open.asks.now.lists_rows()
    }

    fn reads_the_card(&mut self, cx: &mut Context<Self>) {
        self.card.of = Some((self.route, self.is_a_screen()));
        self.card.said = Vec::new();
        self.card.lit = BTreeMap::new();
        let today = self.date_here();
        let (table, view) = match self.route {
            Route::List => return,
            Route::View(..) if self.is_a_screen() => return,
            Route::Row(table, row) => {
                return cx.stand(
                    self,
                    |view| &mut view.card.row,
                    ask::Row { table, row, today },
                    |row| row.and_then(|row| row.read()),
                    |view, _| view.lights_the_card(),
                );
            }
            Route::Table(table) => (table, None),
            Route::View(table, view) => (table, Some(view)),
        };
        cx.stand(
            self,
            |view| &mut view.card.rows,
            ask::Rows {
                table,
                view,
                pick: None,
                columns: None,
                today,
                page: PageRequest::resume(None, SHOWN as u64),
            },
            |rows| rows.read(),
            |_, _| {},
        );
    }

    /// Lights the cells of the row that say something else than they did, where somebody else wrote.
    fn lights_the_card(&mut self) {
        let Some(Some(row)) = self.card.row.ready() else {
            return;
        };
        let was = std::mem::replace(&mut self.card.said, row.cells.clone());
        let is_told = !was.is_empty() & (Some(row.changed_by) != self.account);
        let is_new = |cell: &&(String, String)| is_told & !was.contains(cell);
        let new = row.cells.iter().filter(is_new);
        self.card.lit = new
            .map(|(column, _)| (column.clone(), row.changed))
            .collect();
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this.
    pub(crate) fn in_its_card(
        &self,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.card.is_heard {
            let unframed = div().id("tables-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        let is_a_card = self.card.is_framed & (self.route != Route::List);
        if !is_a_card {
            return None;
        }
        let theme = *cx.global::<Theme>();
        let lines = match self.route {
            Route::Row(..) => self.row_card(ladder, &theme, cx),
            _ if self.is_a_screen() => {
                let screen = crate::ui::screen::drawn(self, ladder, &theme, cx);
                screen.into_iter().collect()
            }
            _ => self.rows_card(ladder, &theme),
        };
        let card = div()
            .id("tables-card")
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(space::XS)
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_type(ladder.body)
            .children(lines);
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.opens.shows("tables-card", card))
    }

    fn row_card(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(Some(row)) = self.card.row.ready() else {
            return Vec::new();
        };
        let cells = row.cells.iter().filter(|(_, said)| **said != row.name);
        let cells = cells.filter(|(_, said)| !said.is_empty()).take(SHOWN);
        let mut lines: Vec<AnyElement> = cells
            .map(|(column, said)| {
                let dot = self.marked(column, said, theme);
                let said = self.as_shown(column, said);
                let lit = self.card.lit.get(column).map(|at| {
                    let id = ElementId::Name(format!("tables-card-lit-{at}").into());
                    design::written_light(id, theme)
                });
                pair(column.clone(), said, (lit, dot), ladder, theme).into_any_element()
            })
            .collect();
        let at = row.changed;
        let who = self.named(row.changed_by);
        let when = cx
            .timed(move |now| design::moment(at, now))
            .unwrap_or_default();
        let changed = design::quiet(say!(who_changed_it, who, when), theme);
        lines.push(changed.into_any_element());
        lines
    }

    fn rows_card(&self, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
        let Some(Some(found)) = self.card.rows.ready() else {
            return Vec::new();
        };
        let lines = found.rows.iter().map(|row| {
            let cells = found.columns.iter().zip(&row.cells);
            let mut cells = cells.map(|(column, said)| self.as_shown(column, said));
            let name = cells.next().unwrap_or_default();
            let rest = cells.filter(|said| !said.is_empty()).take(3);
            let rest = rest.collect::<Vec<_>>().join(" · ");
            pair(name, rest, (None, None), ladder, theme).into_any_element()
        });
        let mut lines: Vec<AnyElement> = lines.collect();
        let left = found.found.unwrap_or_default() as usize;
        if left > found.rows.len() {
            let more = (left - found.rows.len()) as u64;
            let more = design::quiet(say!(more_rows, rows = more), theme);
            lines.push(more.into_any_element());
        }
        lines
    }

    fn column_named(&self, name: &str) -> Option<&Column> {
        let columns = &self.open.table()?.columns;
        columns.iter().find(|of| of.name == name)
    }

    /// The mark of a choice in the column of a name.
    fn marked(&self, column: &str, said: &str, theme: &Theme) -> Option<Div> {
        let column = self.column_named(column)?;
        dot(
            column,
            &answered(&self.open.rulebook, column, said, None),
            theme,
        )
    }

    /// What an answer says of a cell in the column of a name, as the table shows it.
    fn as_shown(&self, column: &str, said: &str) -> String {
        match self.column_named(column) {
            Some(column) => in_words(
                self,
                column,
                &answered(&self.open.rulebook, column, said, None),
            ),
            None => said.to_owned(),
        }
    }
}

fn pair(
    name: String,
    said: String,
    (lit, dot): (Option<Stateful<Div>>, Option<Div>),
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let name = div()
        .flex_none()
        .w(design::rem(120.))
        .truncate()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(name);
    let said = div()
        .flex_1()
        .min_w_0()
        .relative()
        .flex()
        .items_center()
        .gap(space::XS)
        .children(lit)
        .children(dot)
        .child(div().min_w_0().truncate().child(said));
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(name)
        .child(said)
}
