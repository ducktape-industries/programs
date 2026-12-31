//! The cell a person is in. It takes words at once, the arrows, Enter and Tab go on to the next one,
//! and leaving it writes what was typed.
use tables_contract::sheet;
use tables_contract::{Cell, Column, ColumnEdit, Kind, Op};
use view::accounts::Found;
use view::prelude::*;
use view::wire::keyboard::{Key, Named};
use view::wire::{Edge, ElementIdWire, KeyClaim, WidgetCommand};

use crate::arranged::Line;
use crate::asks::hash;
use crate::offered::{Offer, offered};
use crate::sends::Then;
use crate::{Route, Tables};

pub(crate) const GRID: &str = "tables-grid";
/// The narrowest a list under a cell is, whose words are longer than a narrow column.
const LIST_W: f32 = 220.;

pub(crate) struct At {
    pub(crate) row: u64,
    pub(crate) column: u32,
    pub(crate) among: Among,
    pub(crate) takes: Takes,
    /// The words that are typed, or what a cell that takes none says.
    pub(crate) field: TextField,
    was: String,
    /// All it says is picked out, as on coming to it by keys: what is typed next takes its place, and
    /// ← and → go on to the cells beside it.
    pub(crate) is_picked_out: bool,
    pub(crate) picking: Option<Picking>,
}

/// The list open over a cell that holds a choice or a person.
#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
    /// The line that is lit was gone to by the arrows, and not come to by what is typed.
    is_walked: bool,
    /// What was typed when it was lit.
    lit_over: String,
    /// A syllable is being put together in the cell itself, which moving the keyboard would cut off.
    is_composing: bool,
    /// Entered while nobody knew yet whom the words find: they are taken once that is known.
    entered: Option<Entered>,
}

struct Entered {
    typed: String,
    /// Where the key that entered them leads after that.
    goes: Option<Way>,
}

impl Picking {
    pub(crate) fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

/// Where a cell is written: in its line, or among the fields of its row, which may stand beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Among {
    Rows,
    Fields,
}

/// How a cell of a kind is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Takes {
    Words,
    /// One of a list.
    One,
    YesOrNo,
    /// It is worked out.
    Nothing,
}

pub(crate) fn takes(column: &Column) -> Takes {
    let has_a_list = column.made().is_some_and(|made| !made.offers.is_empty());
    match column.kind {
        _ if has_a_list => Takes::One,
        Kind::Choice | Kind::Person => Takes::One,
        Kind::YesNo => Takes::YesOrNo,
        Kind::Calculates { .. } => Takes::Nothing,
        _ => Takes::Words,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The way a key leads out of a cell, where it leads out of it.
pub(crate) fn leads(event: &KeyDownEvent) -> Option<Way> {
    let keystroke = &event.keystroke;
    match (keystroke.key.as_str(), keystroke.modifiers.shift) {
        ("up", _) => Some(Way::Up),
        ("down", _) | ("enter", false) => Some(Way::Down),
        ("enter", true) => Some(Way::Up),
        ("left", _) | ("tab", true) => Some(Way::Left),
        ("right", _) | ("tab", false) => Some(Way::Right),
        _ => None,
    }
}

/// The key that pastes, taken from the field because more than one cell may have been copied.
fn paste() -> KeyClaim {
    KeyClaim {
        key: Key::Character("v".into()),
        modifiers: Default::default(),
        command: true,
    }
}

fn bare(key: Named) -> KeyClaim {
    KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

impl At {
    pub(crate) fn has_typed(&self) -> bool {
        self.field.text() != self.was
    }

    /// Whether what is typed next takes the place of all it says.
    fn is_all_picked_out(&self) -> bool {
        self.is_picked_out & (self.field.selection() == (0..self.field.text().len()))
    }

    /// The keys the cell takes from its field, wherever the caret is and at the ends of what it says.
    pub(crate) fn claims(&self, gives_up_tab: bool) -> (Vec<KeyClaim>, Vec<(Edge, KeyClaim)>) {
        let mut anywhere = vec![
            bare(Named::ArrowUp),
            bare(Named::ArrowDown),
            bare(Named::Escape),
        ];
        if self.among == Among::Rows {
            anywhere.push(paste());
        }
        if gives_up_tab {
            let mut back = bare(Named::Tab);
            back.modifiers.shift = true;
            anywhere.extend([bare(Named::Tab), back]);
        }
        match self.takes {
            Takes::One => {
                anywhere.push(bare(Named::Enter));
                if self.is_all_picked_out() {
                    anywhere.push(bare(Named::Space));
                }
            }
            Takes::YesOrNo => anywhere.push(bare(Named::Space)),
            Takes::Words | Takes::Nothing => {}
        }
        let sides = [
            (Edge::Start, bare(Named::ArrowLeft)),
            (Edge::End, bare(Named::ArrowRight)),
        ];
        let takes_none = matches!(self.takes, Takes::YesOrNo | Takes::Nothing);
        match self.is_all_picked_out() | takes_none {
            true => {
                anywhere.extend(sides.map(|(_, claim)| claim));
                (anywhere, Vec::new())
            }
            false => (anywhere, sides.into()),
        }
    }
}

impl Tables {
    pub(crate) fn id_of_cell(&self, row: u64, column: u32, among: Among) -> String {
        let of = match among {
            Among::Rows => "cell",
            Among::Fields => "field",
        };
        format!("{of}-{}-{column}", self.open.named_by(row))
    }

    pub(crate) fn id_of_written(&self, at: &At) -> String {
        self.id_of_cell(at.row, at.column, at.among)
    }

    /// Gives the keyboard to the cell that is being written.
    fn puts_the_keyboard_in(&self, window: &mut Window) {
        if let Some(at) = &self.open.at {
            window.focus(ElementId::Name(self.id_of_written(at).into()));
        }
    }

    /// Goes to a cell: by keys all it says is picked out, by a press the caret stands in it.
    pub(crate) fn enter(
        &mut self,
        (row, column): (u64, u32),
        among: Among,
        by_keys: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(cx);
        let stays_in_its_row = self.open.at.as_ref().is_some_and(|at| at.row == row);
        self.open.at = None;
        if !stays_in_its_row {
            self.catches_up();
        }
        let Some(of) = self.open.column(column).cloned() else {
            return cx.notify();
        };
        let takes = takes(&of);
        let was = self.words_in(&of, row);
        self.open.at = Some(At {
            row,
            column,
            among,
            takes,
            field: TextField::new(&was),
            was,
            is_picked_out: by_keys,
            picking: None,
        });
        self.lights(row, column, cx);
        self.puts_the_keyboard_in(window);
        if matches!(takes, Takes::Words | Takes::One) & by_keys {
            let id = self.id_of_cell(row, column, among);
            let target = vec![ElementIdWire::Name(id.into())];
            window.dispatch(WidgetCommand::SelectAll { target });
        }
        cx.notify();
    }

    /// A table that was made here just now is typed in at once, where its cells are typed in.
    pub(crate) fn begins_in_the_first_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_there = self.open.begins_in_a_cell & self.open.is_whole();
        let first = self.open.shown().first().map(|column| column.column);
        let Some(first) = first.filter(|_| is_there) else {
            return;
        };
        self.open.begins_in_a_cell = false;
        if !crate::ui::stands_alone(window, cx) {
            let cell = (self.sends.draft(), first);
            self.enter(cell, Among::Rows, true, window, cx);
        }
    }

    /// What the cell a person is in says: the words to type, or what it shows where it takes none.
    fn words_in(&self, column: &Column, row: u64) -> String {
        let cell = self.open.cell(row, column.column);
        match (&column.kind, &cell) {
            (_, Cell::Person(account)) => self.named(*account),
            (_, Cell::Yes(yes)) => if *yes { say!(yes) } else { say!(no) }.to_owned(),
            (Kind::Calculates { .. }, _) => {
                let table = self.open.table();
                let columns = table.map(|table| table.columns.iter());
                let mut named = columns.into_iter().flatten();
                let of = |of: &&Column| of.column == column.column;
                match named.find(of).map(|of| &of.kind) {
                    Some(Kind::Calculates { formula, .. }) => format!("= {formula}"),
                    _ => String::new(),
                }
            }
            _ => sheet::text(column, &cell),
        }
    }

    /// Says anew what the cell holds after one of a list was put into it.
    pub(crate) fn says_anew(&mut self) {
        let at = self.open.at.as_ref().map(|at| (at.row, at.column));
        let Some((row, column)) = at else {
            return;
        };
        let Some(column) = self.open.column(column).cloned() else {
            return;
        };
        let now = self.words_in(&column, row);
        if let Some(at) = &mut self.open.at {
            at.field = TextField::new(&now);
            at.was = now;
        }
    }

    /// The arrows go on from the cell a person is in once they leave it.
    fn lights(&mut self, row: u64, column: u32, cx: &App) {
        let line = self.line_of(row);
        let shown = self.open.shown();
        let cell = shown.iter().position(|of| of.column == column);
        if let Some(line) = line {
            self.open.lit = (line, cell.unwrap_or_default());
            let nearest = ScrollStrategy::Nearest;
            self.open.scroll.scroll_to_item(line, nearest);
            self.shows_column(column, cx);
        }
    }

    fn line_of(&self, row: u64) -> Option<usize> {
        let lines = &self.open.arranged.lines;
        match row == self.sends.draft() {
            true => lines.len().checked_sub(1),
            false => self.open.arranged.line_of(row),
        }
    }

    /// The row a line is of.
    pub(crate) fn row_at(&self, line: usize) -> Option<u64> {
        match self.open.arranged.lines.get(line)? {
            Line::Head(_) => None,
            Line::Row { row, .. } => Some(*row),
            Line::New => Some(self.sends.draft()),
        }
    }

    /// Writes what was typed where a person is, if it says something else now.
    pub(crate) fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(at) = &self.open.at else {
            return;
        };
        let now = at.field.text();
        if now == at.was {
            return;
        }
        let (row, column, takes) = (at.row, at.column, at.takes);
        let is_one_of = |column: &Column| {
            let choice = sheet::choice_named(&column.choices, &now);
            column.made().is_some() | choice.is_some_and(|choice| !choice.removed)
        };
        let goes_in = match takes {
            Takes::One => now.is_empty() | self.open.column(column).is_some_and(is_one_of),
            _ => true,
        };
        if goes_in {
            if let Some(at) = &mut self.open.at {
                at.was = now.clone();
            }
            self.put_in(row, column, now, cx);
        }
    }

    fn put_in(&mut self, row: u64, column: u32, to: String, cx: &mut Context<Self>) {
        match row == self.sends.draft() {
            true => {
                self.begin_row(column, to, cx);
            }
            false => self.write(row, column, to, cx),
        }
    }

    pub(crate) fn leaves_cell(&mut self, cx: &mut Context<Self>) {
        self.commit(cx);
        self.open.at = None;
        self.catches_up();
        cx.notify();
    }

    /// The keyboard went elsewhere. The rows keep their places until what was typed has landed: a press
    /// that took the keyboard away is still on its way to one of them.
    pub(crate) fn lost_the_keyboard(&mut self, row: u64, column: u32, cx: &mut Context<Self>) {
        let is_here = |at: &At| (at.row, at.column, at.picking.is_none()) == (row, column, true);
        if self.open.at.as_ref().is_some_and(is_here) {
            self.commit(cx);
            self.open.at = None;
            cx.notify();
        }
    }

    /// Escape: what was typed is let go first, and the next one leaves the cell.
    pub(crate) fn gives_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = &mut self.open.at else {
            return;
        };
        let was_picking = at.picking.take().is_some();
        let has_typed = at.field.text() != at.was.as_str();
        if has_typed {
            at.field = TextField::new(&at.was);
        }
        if was_picking | has_typed {
            self.puts_the_keyboard_in(window);
            return cx.notify();
        }
        let among = at.among;
        self.leaves_cell(cx);
        if among == Among::Rows {
            window.focus(GRID);
        }
    }

    pub(crate) fn steps(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        let Some(at) = &self.open.at else {
            return;
        };
        let (row, column, among) = (at.row, at.column, at.among);
        let to = match among {
            Among::Fields => self.field_beside(column, way).map(|column| (row, column)),
            Among::Rows => self.cell_beside(row, column, way),
        };
        match to {
            Some(to) => self.enter(to, among, true, window, cx),
            None => cx.notify(),
        }
    }

    fn field_beside(&self, column: u32, way: Way) -> Option<u32> {
        let columns = &self.open.columns;
        let at = columns.iter().position(|of| of.column == column)?;
        let to = match way {
            Way::Up | Way::Left => at.checked_sub(1)?,
            Way::Down | Way::Right => at + 1,
        };
        columns.get(to).map(|of| of.column)
    }

    fn cell_beside(&self, row: u64, column: u32, way: Way) -> Option<(u64, u32)> {
        let shown = self.open.shown();
        let at = shown.iter().position(|of| of.column == column)?;
        let line = self.line_of(row)?;
        match way {
            Way::Left => Some((row, shown.get(at.checked_sub(1)?)?.column)),
            Way::Right => Some((row, shown.get(at + 1)?.column)),
            Way::Up => {
                let row = (0..line).rev().find_map(|line| self.row_at(line))?;
                Some((row, column))
            }
            Way::Down => {
                let lines = line + 1..self.open.arranged.lines.len();
                let row = lines.into_iter().find_map(|line| self.row_at(line))?;
                Some((row, column))
            }
        }
    }

    /// A press on a line, or Enter on it.
    pub(crate) fn presses(
        &mut self,
        line: usize,
        cell: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Line::Head(head)) = self.open.arranged.lines.get(line) {
            let said = self
                .open
                .arranged
                .heads
                .get(*head)
                .map(|of| of.said.clone());
            self.open.lit.0 = line;
            self.open.asks.toggles(&said.unwrap_or_default());
            self.leaves_cell(cx);
            return self.rearrange(cx);
        }
        let by_keys = cell.is_none();
        let at = cell.unwrap_or(self.open.lit.1);
        let column = self.open.shown().get(at).map(|column| column.column);
        let (Some(row), Some(column)) = (self.row_at(line), column) else {
            return;
        };
        if !self.may_write() {
            self.open.lit = (line, at);
            return cx.notify();
        }
        self.enter((row, column), Among::Rows, by_keys, window, cx);
        if !by_keys {
            self.opens_what_it_takes(cx);
        }
    }

    /// A press on the cell that is being written, where nothing is typed.
    pub(crate) fn presses_the_written(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.open.at.as_ref().map(|at| at.takes) {
            Some(Takes::One) => self.opens_the_list(cx),
            Some(Takes::YesOrNo) => {
                self.ticks(None, cx);
                self.puts_the_keyboard_in(window);
            }
            _ => {}
        }
    }

    /// A press on a cell that holds one of a list opens the list at once.
    pub(crate) fn opens_what_it_takes(&mut self, cx: &mut Context<Self>) {
        let is_one = self
            .open
            .at
            .as_ref()
            .is_some_and(|at| at.takes == Takes::One);
        if is_one {
            self.opens_the_list(cx);
        }
    }

    pub(crate) fn opens_row(&mut self, row: u64, cx: &mut Context<Self>) {
        let is_kept = self.open.rows.contains_key(&row);
        if let Some(table) = self.route.table().filter(|_| is_kept) {
            self.commit(cx);
            self.go(Route::Row(table, row), cx);
        }
    }

    /// Yes becomes no and anything else yes, or what `to` says.
    pub(crate) fn ticks(&mut self, to: Option<bool>, cx: &mut Context<Self>) {
        let Some(at) = &self.open.at else {
            return;
        };
        let (row, column) = (at.row, at.column);
        let is_yes = self.open.cell(row, column) == Cell::Yes(true);
        let to = match to.unwrap_or(!is_yes) {
            true => "yes",
            false => "no",
        };
        self.put_in(row, column, to.to_owned(), cx);
        self.says_anew();
    }

    /// The list opens at what the cell holds.
    pub(crate) fn opens_the_list(&mut self, cx: &mut Context<Self>) {
        let mut list = Picking::default();
        let Some(at) = &self.open.at else {
            return;
        };
        if let Some(column) = self.open.column(at.column) {
            let mut offers = offered(self, at, column, &list).into_iter();
            list.active = offers.position(|offer| offer.is_it).unwrap_or_default();
        }
        let nearest = ScrollStrategy::Nearest;
        list.scroll.scroll_to_item(list.active, nearest);
        if let Some(at) = &mut self.open.at {
            at.picking = Some(list);
            cx.notify();
        }
    }

    /// A key the cell took from its field.
    pub(crate) fn hears_a_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(takes) = self.open.at.as_ref().map(|at| at.takes) else {
            return;
        };
        let is_looking = self.is_looking();
        match (event.keystroke.key.as_str(), takes) {
            ("escape", _) => self.gives_up(window, cx),
            ("v", _) => self.pastes(cx),
            ("enter", Takes::One) if is_looking => self.takes_the_lit(None, window, cx),
            ("tab", Takes::One) if is_looking => self.takes_the_lit(leads(event), window, cx),
            ("enter" | "space", Takes::One) => self.opens_the_list(cx),
            ("space", Takes::YesOrNo) => self.ticks(None, cx),
            _ => {
                if let Some(way) = leads(event) {
                    self.steps(way, window, cx);
                }
            }
        }
    }

    pub(crate) fn places_the_list(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picking = self.open.at.as_mut().and_then(|at| at.picking.as_mut());
        let mut wide = over;
        wide.size.width = wide.size.width.max(px(LIST_W));
        let Some(picking) = picking.filter(|list| list.over != Some(wide)) else {
            return;
        };
        let opens = picking.over.replace(wide).is_none();
        if opens {
            self.follows_the_words(window);
        }
        cx.notify();
    }

    /// Words typed into a cell. One that holds one of a list looks for them there.
    pub(crate) fn hears_words(
        &mut self,
        is_composing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = &mut self.open.at else {
            return;
        };
        let typed = at.field.text();
        let says_else = typed != at.was;
        if says_else {
            at.is_picked_out = false;
        }
        let looks =
            (at.takes == Takes::One) & says_else & !(typed.is_empty() & at.picking.is_none());
        if looks {
            let picking = at.picking.get_or_insert_default();
            picking.search = TextField::new(typed);
            picking.active = 0;
            picking.is_composing = is_composing;
            self.follows_the_words(window);
        }
        cx.notify();
    }

    /// The keyboard goes on in the list's own field once that is there.
    fn follows_the_words(&self, window: &mut Window) {
        let Some(at) = &self.open.at else {
            return;
        };
        let list = at.picking.as_ref();
        let takes_over = list.is_some_and(|list| list.over.is_some() & !list.is_composing);
        if takes_over {
            window.focus(design::picker_search(&self.id_of_list(at)));
        }
    }

    fn is_looking(&self) -> bool {
        let list = self.open.at.as_ref().and_then(|at| at.picking.as_ref());
        list.is_some_and(|list| !list.search.is_blank())
    }

    /// The line of the list that is lit goes into the cell, the first one while words are looked for, and
    /// the keyboard goes on where `goes` leads. Whom words find is identity's to say, so until it did
    /// the first line is of the words before, and these are kept.
    pub(crate) fn takes_the_lit(
        &mut self,
        goes: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.open.at.as_ref();
        let at = at.and_then(|at| Some((at, at.picking.as_ref()?, self.open.column(at.column)?)));
        let Some((at, list, column)) = at else {
            return;
        };
        let typed = list.typed();
        let is_the_first_found =
            (column.kind == Kind::Person) & (list.active == 0) & !typed.is_empty();
        if is_the_first_found & !self.people.is_of(&typed) {
            let is_out = self.people.is_out(&typed);
            if let Some(list) = self.open.at.as_mut().and_then(|at| at.picking.as_mut()) {
                list.entered = is_out.then_some(Entered { typed, goes });
            }
            return cx.notify();
        }
        let offers = offered(self, at, column, list);
        let lit = list.active.min(offers.len().saturating_sub(1));
        let Some(Offer { puts, is_new, .. }) = offers.into_iter().nth(lit) else {
            return;
        };
        self.picks(puts, is_new, window, cx);
        if let Some(way) = goes {
            self.steps(way, window, cx);
        }
    }

    pub(crate) fn id_of_list(&self, at: &At) -> String {
        format!("{}-list", self.id_of_written(at))
    }

    pub(crate) fn moves_in_the_list(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(picking) = self.open.at.as_mut().and_then(|at| at.picking.as_mut()) {
            let typed = picking.search.text();
            picking.active = to;
            picking.is_walked = picking.lit_over == typed;
            picking.lit_over = typed;
            cx.notify();
        }
    }

    /// Tab in the list goes on to the next cell. The line that is lit goes into this one where somebody
    /// looked for it or walked to it, and else it stays as it was.
    pub(crate) fn tabs_out_of_the_list(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let list = self.open.at.as_ref().and_then(|at| at.picking.as_ref());
        let is_meant = list.is_some_and(|list| list.is_walked) | self.is_looking();
        let Some(way) = leads(event) else {
            return;
        };
        if is_meant {
            return self.takes_the_lit(Some(way), window, cx);
        }
        self.closes_the_list(window, cx);
        self.steps(way, window, cx);
    }

    pub(crate) fn closes_the_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = &mut self.open.at else {
            return;
        };
        at.picking = None;
        at.field = TextField::new(&at.was);
        self.puts_the_keyboard_in(window);
        cx.notify();
    }

    /// Puts one of the list into the cell. A choice the column doesn't have yet becomes one of its.
    pub(crate) fn picks(
        &mut self,
        to: String,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(at), Some(table)) = (&self.open.at, self.route.table()) else {
            return;
        };
        let (row, column) = (at.row, at.column);
        if is_new {
            let op = Op::EditColumn {
                table,
                column: hash(column),
                edit: ColumnEdit::AddChoice(to.clone()),
                from: None,
            };
            self.act(op, Then::Nothing, cx);
        }
        let of = self.open.column(column);
        let is_there = of.is_some_and(|of| {
            self.open.rulebook.read(of, &to, None) == self.open.cell(row, column)
        });
        if !is_there {
            self.put_in(row, column, to, cx);
        }
        self.says_anew();
        self.closes_the_list(window, cx);
    }

    /// Looks for whoever is typed over a cell that holds a person.
    pub(crate) fn look_for_whom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.open.at.as_ref();
        let picking = at.and_then(|at| Some((at.column, at.picking.as_ref()?)));
        let of_people = picking.filter(|(column, _)| {
            let column = self.open.column(*column);
            column.is_some_and(|column| column.kind == Kind::Person)
        });
        let Some((_, picking)) = of_people else {
            return self.people.close();
        };
        let typed = picking.typed();
        Found::look(
            self,
            &typed,
            cx,
            |view| &mut view.people,
            |view| &mut view.accounts,
        );
        let is_out = self.people.is_out(&typed);
        let list = self.open.at.as_mut().and_then(|at| at.picking.as_mut());
        let entered = list.and_then(|list| {
            list.entered
                .take_if(|entered| !is_out | (entered.typed != typed))
        });
        if let Some(entered) = entered.filter(|entered| entered.typed == typed) {
            self.takes_the_lit(entered.goes, window, cx);
        }
    }

    /// Asks again for whoever could not be looked for.
    pub(crate) fn looks_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follows_the_words(window);
        Found::show_more(self, cx, |view| &mut view.people, |view| &mut view.accounts);
    }
}
