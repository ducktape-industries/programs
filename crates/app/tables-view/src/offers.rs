//! What stands over the page: the menus, whose lines each do one thing or open another, the forms, and
//! where a cell's value is from.
use tables_contract::{ColumnEdit, Every, Kind, Op, Total, ask};
use view::prelude::*;
use view::sentence::in_english;
use view::{Pixels, Sensor};

use crate::asks::{Drawing, hash};
use crate::form::{Form, Naming};
use crate::held::{Shows, Side};
use crate::sends::Then;
use crate::words;
use crate::{Route, Tables, arranged};

/// Where a menu stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Stands {
    /// As a sheet over the page: under a finger, by the keyboard, and in a pane as narrow as a phone.
    AsASheet,
    /// Beside the control that dropped it, once that has said where it lies.
    Asks,
    By(Bounds<Pixels>),
}

/// What was pressed for a menu, by which it then stands: the button that is there for it, or the chip that
/// says what was asked by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opener {
    Button,
    Chip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Table,
    /// The files a table goes out as.
    Files,
    /// A saved view.
    View(u64),
    /// The columns that are hidden.
    Hidden,
    Column(u32),
    FilterBy,
    SortBy,
    GroupBy,
    /// What of a date rows are put together by.
    Every(u32),
    Total(u32),
    /// What a column of a file is read as.
    ReadAs(usize),
    /// The sheets of a file.
    Sheets,
    /// The columns that tell the rows of a file apart.
    MatchBy,
    /// The ways to look at the rows that one more view can be.
    NewView,
    /// The rows on a day of a calendar, or all the rows with no day.
    Day(Option<i32>),
    /// Every view, where there is no room for the tab of each.
    Views,
    Row(u64),
}

pub(crate) enum Over {
    Menu {
        menu: Menu,
        opener: Opener,
        stands: Stands,
        active: usize,
    },
    Form {
        form: Form,
        is_out: bool,
    },
    /// Where the value of a cell is from.
    Source {
        row: u64,
        column: u32,
    },
    /// Everything that is asked of the rows, on a phone.
    Asks,
}

impl Over {
    pub(crate) fn is_busy(&self) -> bool {
        matches!(self, Over::Form { is_out: true, .. })
    }

    /// A form whose op was refused is there to be sent again.
    pub(crate) fn sent_back(self) -> Over {
        match self {
            Over::Form { form, .. } => Over::Form {
                form,
                is_out: false,
            },
            over => over,
        }
    }
}

/// What one line of a menu does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Does {
    Opens(Menu),
    SortsBy(Option<(u32, bool)>),
    FiltersBy(u32),
    GroupsBy(Option<(u32, Option<Every>)>),
    Totals(u32, Total),
    ChangesColumn(u32),
    AddsColumnBefore(u32),
    Moves(u32, Option<u32>),
    Hides(u32),
    ShowsColumn(u32),
    ShowsEveryColumn,
    TakesColumnOff(u32),
    Names(Naming),
    TakesViewOff(u64),
    TakesTableOff,
    DeletesRow(u64),
    GoesTo(Route),
    ShowsPast,
    Saves(crate::leaves::As),
    ReadsAs(usize, crate::form::KindIs),
    TakesSheet(usize),
    MatchesBy(u32),
    PicksAFile,
    /// One more view of the rows that are looked at, drawn this way by this column.
    AddsView(Drawing, Option<u32>),
    OpensRow(u64),
}

pub(crate) struct Offer {
    pub(crate) icon: SharedString,
    pub(crate) words: String,
    pub(crate) is_picked: bool,
    pub(crate) is_danger: bool,
    pub(crate) does: Does,
}

fn offer(icon: impl Into<SharedString>, words: impl Into<String>, does: Does) -> Offer {
    Offer {
        icon: icon.into(),
        words: words.into(),
        is_picked: false,
        is_danger: false,
        does,
    }
}

impl Offer {
    fn picked(self, is_picked: bool) -> Offer {
        Offer { is_picked, ..self }
    }

    fn danger(self) -> Offer {
        Offer {
            is_danger: true,
            ..self
        }
    }
}

const TOTALS: [Total; 7] = [
    Total::None,
    Total::Sum,
    Total::Average,
    Total::Lowest,
    Total::Highest,
    Total::Filled,
    Total::Different,
];

impl Tables {
    pub(crate) fn offers(&self, menu: Menu) -> Vec<Offer> {
        match menu {
            Menu::Table => self.offers_of_the_table(),
            Menu::Files => self.offers_of_files(),
            Menu::View(view) => vec![
                offer("pencil", say!(rename_view), Does::Names(Naming::View(view))),
                offer("trash", say!(take_view_off), Does::TakesViewOff(view)).danger(),
            ],
            Menu::Hidden => self.offers_of_hidden_columns(),
            Menu::Column(column) => self.offers_of_a_column(column),
            Menu::FilterBy => self.each_column(|column| Does::FiltersBy(column.column)),
            Menu::SortBy => self.offers_to_sort(),
            Menu::GroupBy => self.offers_to_group(),
            Menu::Every(column) => {
                let now = self.open.asks.now.grouped_by();
                let every = arranged::EVERY.into_iter().map(|every| {
                    let by = (column, Some(every));
                    let does = Does::GroupsBy(Some(by));
                    offer("calendar", words::every(every), does).picked(now == Some(by))
                });
                every.collect()
            }
            Menu::Total(column) => {
                let now = self.open.column(column).map(|column| column.total);
                let totals = TOTALS.into_iter().map(|total| {
                    let does = Does::Totals(column, total);
                    offer("sigma", words::total(total), does).picked(now == Some(total))
                });
                totals.collect()
            }
            Menu::ReadAs(at) => self.offers_to_read_as(at),
            Menu::Sheets => self.offers_of_sheets(),
            Menu::MatchBy => self.offers_to_match_by(),
            Menu::NewView => self.offers_of_views(),
            Menu::Day(day) => self.offers_of_a_day(day),
            Menu::Views => self.offers_of_every_view(),
            Menu::Row(row) => {
                let deletes = offer("trash", say!(delete_row), Does::DeletesRow(row));
                vec![deletes.danger()]
            }
        }
    }

    fn offers_of_every_view(&self) -> Vec<Offer> {
        let views = self.views().into_iter().map(|view| {
            let does = Does::GoesTo(view.route);
            let icon = view.icon.unwrap_or("table");
            offer(icon, view.name, does).picked(view.route == self.table_route())
        });
        views.collect()
    }

    /// A list, a board by each column whose cells are few things, a calendar by each of dates.
    fn offers_of_views(&self) -> Vec<Offer> {
        let list = Does::AddsView(Drawing::Rows, None);
        let mut offers = vec![offer("table", say!(a_list), list)];
        let columns = self.open.columns.iter();
        offers.extend(columns.clone().filter_map(|column| {
            let has_a_list = column.made().is_some_and(|made| !made.offers.is_empty());
            let of_few = matches!(column.kind, Kind::Choice | Kind::Person | Kind::YesNo);
            let does = Does::AddsView(Drawing::Board, Some(column.column));
            let words = say!(board_by, column = column.name.clone());
            (of_few | has_a_list).then(|| offer("square-kanban", words, does))
        }));
        offers.extend(columns.filter_map(|column| {
            let of_days = matches!(column.kind, Kind::Date { .. });
            let by = Drawing::Calendar(column.column);
            let words = say!(calendar_by, column = column.name.clone());
            of_days.then(|| offer("calendar", words, Does::AddsView(by, None)))
        }));
        offers
    }

    fn offers_of_a_day(&self, day: Option<i32>) -> Vec<Offer> {
        let arranged = &self.open.arranged;
        let of = arranged.heads.iter().filter(|head| head.day() == day);
        let rows = of.flat_map(|head| &arranged.order[head.of.clone()]);
        let rows = rows.map(|row| {
            let name = crate::ui::row_name(self, *row);
            offer("table", name, Does::OpensRow(*row))
        });
        rows.collect()
    }

    /// Saves the rows that are looked at as a view that is drawn another way, and opens it. A list is
    /// asked a name for, since nothing says what it is of; a board and a calendar are called by theirs.
    fn adds_view(
        &mut self,
        drawn: Drawing,
        by: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let column = |number: u32| self.open.column(number).map(|column| column.name.clone());
        let name = match drawn {
            Drawing::Rows | Drawing::Screen(_) => None,
            Drawing::Board => by
                .and_then(column)
                .map(|column| in_english(|| say!(by_column, column))),
            Drawing::Calendar(by) => column(by),
        };
        let now = &mut self.open.asks.now;
        now.drawn = drawn;
        if let Some(by) = by {
            now.group_by(Some((by, None)));
        }
        self.asks_otherwise(cx);
        match name {
            Some(name) => self.saves_view(None, name, cx),
            None => self.opens_form(Form::name(Naming::NewView, ""), window, cx),
        }
    }

    fn each_column(&self, does: impl Fn(&tables_contract::Column) -> Does) -> Vec<Offer> {
        let columns = self.open.columns.iter();
        let line = |column| {
            let icon = words::column_icon(column);
            offer(icon, column.name.clone(), does(column))
        };
        columns.map(line).collect()
    }

    fn offers_to_sort(&self) -> Vec<Offer> {
        let now = &self.open.asks.now;
        let mut offers = self.each_column(|column| {
            let down = match now.sorted_by(column.column) {
                Some(down) => !down,
                None => words::begins_with_the_largest(&column.kind),
            };
            Does::SortsBy(Some((column.column, down)))
        });
        for (offer, column) in offers.iter_mut().zip(&self.open.columns) {
            if let Some(down) = now.sorted_by(column.column) {
                offer.is_picked = true;
                offer.words = words::sorted(column, down);
            }
        }
        if !now.sorts().is_empty() {
            offers.push(offer("x", say!(not_sorted), Does::SortsBy(None)));
        }
        offers
    }

    fn offers_to_group(&self) -> Vec<Offer> {
        let now = self.open.asks.now.grouped_by().map(|(column, _)| column);
        let mut offers = self.each_column(|column| match column.kind {
            Kind::Date { .. } => Does::Opens(Menu::Every(column.column)),
            _ => Does::GroupsBy(Some((column.column, None))),
        });
        for (offer, column) in offers.iter_mut().zip(&self.open.columns) {
            offer.is_picked = now == Some(column.column);
        }
        let is_a_board = self.open.asks.now.drawn == Drawing::Board;
        if now.is_some() & !is_a_board {
            offers.push(offer("x", say!(not_grouped), Does::GroupsBy(None)));
        }
        offers
    }

    fn offers_of_a_column(&self, number: u32) -> Vec<Offer> {
        let Some(column) = self.open.column(number) else {
            return Vec::new();
        };
        let (up, down) = words::sort_ways(&column.kind);
        let sorted = self.open.asks.now.sorted_by(number);
        let sorts = |down| Does::SortsBy(Some((number, down)));
        let groups = match column.kind {
            Kind::Date { .. } => Does::Opens(Menu::Every(number)),
            _ => Does::GroupsBy(Some((number, None))),
        };
        let mut offers = vec![
            offer("arrow-up", up, sorts(false)).picked(sorted == Some(false)),
            offer("arrow-down", down, sorts(true)).picked(sorted == Some(true)),
            offer("funnel", say!(filter_by_it), Does::FiltersBy(number)),
            offer("rows-3", say!(group_by_it), groups),
        ];
        if !self.may_write() {
            return offers;
        }
        let columns = &self.open.columns;
        let at = columns.iter().position(|of| of.column == number);
        let at = at.unwrap_or_default();
        offers.extend([
            offer(
                "sigma",
                say!(total_under_it),
                Does::Opens(Menu::Total(number)),
            ),
            offer("pencil", say!(name_and_kind), Does::ChangesColumn(number)),
            offer(
                "plus",
                say!(new_column_before),
                Does::AddsColumnBefore(number),
            ),
        ]);
        if let Some(before) = at.checked_sub(1).and_then(|at| columns.get(at)) {
            let does = Does::Moves(number, Some(before.column));
            offers.push(offer("arrow-left", say!(move_left), does));
        }
        if at + 1 < columns.len() {
            let before = columns.get(at + 2).map(|column| column.column);
            let does = Does::Moves(number, before);
            offers.push(offer("arrow-right", say!(move_right), does));
        }
        if self.open.shown().len() > 1 {
            offers.push(offer("eye-off", say!(hide_from_view), Does::Hides(number)));
        }
        if columns.len() > 1 {
            let off = offer("trash", say!(take_column_off), Does::TakesColumnOff(number));
            offers.push(off.danger());
        }
        offers
    }

    fn offers_of_the_table(&self) -> Vec<Offer> {
        let mut offers = Vec::new();
        if self.may_write() {
            offers.push(offer(
                "pencil",
                say!(rename_table),
                Does::Names(Naming::Table),
            ));
        }
        offers.push(offer("clock", say!(history), Does::ShowsPast));
        if self.may_write() {
            offers.push(offer("upload", say!(open_a_file), Does::PicksAFile));
        }
        if self.open.is_whole() {
            let does = Does::Opens(Menu::Files);
            offers.push(offer("download", say!(save_as_file), does));
        }
        if self.may_write() {
            let off = offer("trash", say!(take_table_off), Does::TakesTableOff);
            offers.push(off.danger());
        }
        offers
    }

    fn offers_of_files(&self) -> Vec<Offer> {
        use crate::leaves::As;
        let these = say!(excel_these_rows, rows = self.open.arranged.found as u64);
        vec![
            offer("download", these, Does::Saves(As::Excel)),
            offer(
                "download",
                say!(excel_whole_table),
                Does::Saves(As::ExcelWhole),
            ),
            offer("download", say!(csv_these_rows), Does::Saves(As::Csv)),
        ]
    }

    /// The menu of the view that is open, of which every row is none.
    pub(crate) fn menu_of_the_view(&self) -> Option<Menu> {
        let view = self.open.asks.view.filter(|_| self.may_write());
        view.map(Menu::View)
    }

    fn offers_of_hidden_columns(&self) -> Vec<Offer> {
        let hidden = self.open.hidden().into_iter().map(|column| {
            let icon = words::column_icon(column);
            offer(icon, column.name.clone(), Does::ShowsColumn(column.column))
        });
        let all = offer("eye", say!(show_every_column), Does::ShowsEveryColumn);
        hidden.chain([all]).collect()
    }

    fn offers_to_read_as(&self, at: usize) -> Vec<Offer> {
        use crate::form::{KINDS, KindIs};
        let Some(coming) = &self.coming else {
            return Vec::new();
        };
        let now = coming.columns.get(at).map(|reads| KindIs::of(&reads.kind));
        let has_a_formula = coming.has_a_formula(at);
        let kinds = KINDS.into_iter();
        let kinds = kinds.filter(|kind| has_a_formula | (*kind != KindIs::Calculates));
        let offers = kinds.map(|kind| {
            let does = Does::ReadsAs(at, kind);
            offer(words::kind_icon(&kind), words::kind(kind), does).picked(now == Some(kind))
        });
        offers.collect()
    }

    fn offers_of_sheets(&self) -> Vec<Offer> {
        let Some(coming) = &self.coming else {
            return Vec::new();
        };
        let sheets = coming.sheets.iter().enumerate().map(|(at, sheet)| {
            let does = Does::TakesSheet(at);
            offer("table", sheet.name.clone(), does).picked(at == coming.sheet)
        });
        sheets.collect()
    }

    fn offers_to_match_by(&self) -> Vec<Offer> {
        let against = self.coming.as_ref().and_then(|of| of.against.as_ref());
        let Some(against) = against else {
            return Vec::new();
        };
        let columns = against.keys.iter().filter_map(|key| {
            let column = self.open.column(*key)?;
            let icon = words::column_icon(column);
            let offer = offer(icon, column.name.clone(), Does::MatchesBy(*key));
            Some(offer.picked(against.by == Some(*key)))
        });
        columns.collect()
    }

    pub(crate) fn opens_menu(
        &mut self,
        menu: Menu,
        press: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.opens_menu_by((menu, Opener::Button), press, window, cx);
    }

    pub(crate) fn opens_menu_by(
        &mut self,
        (menu, opener): (Menu, Opener),
        press: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_by_keys = matches!(press, ClickEvent::Keyboard(_));
        let is_over_a_sheet = matches!(self.over, Some(Over::Asks));
        let is_alone = is_over_a_sheet | crate::ui::stands_alone(window, cx);
        let stands = match is_by_keys | is_alone {
            true => Stands::AsASheet,
            false => Stands::Asks,
        };
        self.commit(cx);
        self.drops_menu((menu, opener), stands, window, cx);
    }

    /// To be put into the `relative` element around a control that drops a menu: it says where that lies
    /// for as long as the menu waits to hear it.
    pub(crate) fn tells_where(
        &self,
        menu: Menu,
        opener: Opener,
        cx: &Context<Self>,
    ) -> Option<Sensor> {
        let waits = matches!(
            &self.over,
            Some(Over::Menu {
                stands: Stands::Asks,
                ..
            })
        );
        (waits & self.has_open_by(menu, opener)).then(|| {
            let lies = cx.listener(move |view: &mut Self, by: &Bounds<Pixels>, window, cx| {
                view.drops_menu((menu, opener), Stands::By(*by), window, cx);
            });
            design::lies("tables-menu-control").on_bounds(lies)
        })
    }

    /// Whether the menu is open at the button that is there for it.
    pub(crate) fn has_open(&self, menu: Menu) -> bool {
        self.has_open_by(menu, Opener::Button)
    }

    pub(crate) fn has_open_by(&self, menu: Menu, opener: Opener) -> bool {
        let open = match &self.over {
            Some(Over::Menu { menu, opener, .. }) => Some((*menu, *opener)),
            _ => None,
        };
        open == Some((menu, opener))
    }

    fn drops_menu(
        &mut self,
        (menu, opener): (Menu, Opener),
        stands: Stands,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.over = Some(Over::Menu {
            menu,
            opener,
            stands,
            active: 0,
        });
        if matches!(stands, Stands::By(_)) {
            window.focus("tables-menu");
        }
        cx.notify();
    }

    pub(crate) fn opens_form(
        &mut self,
        mut form: Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.said = None;
        if let Form::Column(form) = &mut form {
            form.kinds = Some(crate::form::kinds_made(cx));
        }
        let has_a_field = match &form {
            Form::Filter(form) => {
                let column = self.open.column(form.column);
                // A list to tick stands above the field, and a phone's keyboard would cover it.
                column.is_some_and(|column| form.is_typed(&column.kind) & !form.shows_list(column))
            }
            Form::Column(_) | Form::Name(..) => true,
        };
        if has_a_field {
            window.focus(crate::form::FIELD);
        }
        self.over = Some(Over::Form {
            form,
            is_out: false,
        });
        cx.notify();
    }

    pub(crate) fn closes_over(&mut self, cx: &mut Context<Self>) {
        self.over = None;
        cx.notify();
    }

    pub(crate) fn opens_asks(&mut self, cx: &mut Context<Self>) {
        self.over = Some(Over::Asks);
        cx.notify();
    }

    pub(crate) fn opens_source(&mut self, row: u64, column: u32, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        self.over = Some(Over::Source { row, column });
        self.open.source = Reread::default();
        let column = hash(column);
        let today = self.date_here();
        cx.stand(
            self,
            |view| &mut view.open.source,
            ask::Cell {
                table,
                row,
                column,
                today,
            },
            |read| read.and_then(|read| read.read()),
            |_, _| {},
        );
        cx.notify();
    }

    /// The rows are asked for anew, and shown from the first.
    pub(crate) fn asks_otherwise(&mut self, cx: &mut Context<Self>) {
        self.leaves_cell(cx);
        self.open.starts_at_the_top();
        self.rearrange(cx);
    }

    pub(crate) fn does(
        &mut self,
        does: Does,
        stands: Stands,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.over = None;
        self.said = None;
        match does {
            Does::Opens(menu) => self.drops_menu((menu, Opener::Button), stands, window, cx),
            Does::SortsBy(sort) => {
                self.open.asks.now.sort_by(sort);
                self.asks_otherwise(cx);
            }
            Does::GroupsBy(group) => {
                self.open.asks.now.group_by(group);
                self.open.asks.folded.clear();
                self.asks_otherwise(cx);
            }
            Does::FiltersBy(column) => {
                let form = self
                    .open
                    .column(column)
                    .map(|column| Form::filter(column, None));
                if let Some(form) = form {
                    self.opens_form(form, window, cx);
                }
            }
            Does::Totals(column, total) => self.edits(column, ColumnEdit::Total(total), cx),
            Does::Moves(column, before) => {
                let before = before.map(hash);
                self.edits(column, ColumnEdit::Before(before), cx);
            }
            Does::ChangesColumn(column) => {
                let table = self.open.table();
                let named = table.and_then(|table| {
                    let columns = &table.columns;
                    columns.iter().find(|of| of.column == column).cloned()
                });
                if let Some(column) = named {
                    self.opens_form(Form::of_column(&column, window), window, cx);
                }
            }
            Does::AddsColumnBefore(column) => {
                self.opens_form(Form::new_column(Some(column), window), window, cx);
            }
            Does::Hides(column) => {
                let columns = self.open.columns.clone();
                self.open.asks.now.hide(column, &columns);
                self.asks_otherwise(cx);
            }
            Does::ShowsColumn(column) => {
                let columns = self.open.columns.clone();
                self.open.asks.now.show(column, &columns);
                self.asks_otherwise(cx);
            }
            Does::ShowsEveryColumn => {
                self.open.asks.now.columns.clear();
                self.asks_otherwise(cx);
            }
            Does::Names(naming) => {
                let name = self.name_of(naming);
                self.opens_form(Form::name(naming, &name), window, cx);
            }
            Does::ShowsPast => {
                let shows = Shows::Past;
                self.shows(Some(Side { row: None, shows }), cx);
            }
            Does::Saves(what) => self.saves_a_file(what, cx),
            Does::ReadsAs(column, kind) => self.reads_as(column, kind, cx),
            Does::TakesSheet(sheet) => self.takes_sheet(sheet, cx),
            Does::MatchesBy(column) => self.matches_by(column, cx),
            Does::PicksAFile => self.picks_a_file(window, cx),
            Does::AddsView(drawn, by) => self.adds_view(drawn, by, window, cx),
            Does::OpensRow(row) => self.opens_row(row, cx),
            Does::DeletesRow(row) => self.deletes_row(row, cx),
            Does::GoesTo(route) => self.go(route, cx),
            Does::TakesColumnOff(_) | Does::TakesViewOff(_) | Does::TakesTableOff => {
                self.takes_off(does, cx);
            }
        }
    }

    fn takes_off(&mut self, does: Does, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let from = None;
        let (op, then) = match does {
            Does::TakesColumnOff(column) => {
                let name = self.open.column(column).map(|column| column.name.clone());
                let name = name.unwrap_or_default();
                let column = hash(column);
                let op = Op::RemoveColumn {
                    table,
                    column,
                    from,
                };
                (op, Then::Says(say!(name_is_off, name)))
            }
            Does::TakesViewOff(view) => {
                let name = self.name_of(Naming::View(view));
                self.go(Route::Table(table), cx);
                let op = Op::RemoveView { table, view, from };
                (op, Then::Says(say!(name_is_off, name)))
            }
            _ => {
                let name = self.name_of(Naming::Table);
                let op = Op::Remove { table, from };
                (op, Then::OpensList(say!(name_is_off, name)))
            }
        };
        self.act(op, then, cx);
    }

    /// Changes one thing about a column of the table that is open.
    pub(crate) fn edits(&mut self, column: u32, edit: ColumnEdit, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let op = Op::EditColumn {
            table,
            column: hash(column),
            edit,
            from: None,
        };
        self.act(op, Then::Nothing, cx);
    }

    pub(crate) fn name_of(&self, naming: Naming) -> String {
        let Some(table) = self.open.table() else {
            return String::new();
        };
        match naming {
            Naming::Table => table.name.clone(),
            Naming::NewView => String::new(),
            Naming::View(view) => {
                let view = table.views.iter().find(|one| one.view == view);
                view.map(|view| view.name.clone()).unwrap_or_default()
            }
        }
    }

    pub(crate) fn deletes_row(&mut self, row: u64, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        self.go(self.table_route(), cx);
        let op = Op::Delete {
            table,
            rows: vec![row],
            from: None,
        };
        self.act(op, Then::Says(say!(row_is_deleted).to_owned()), cx);
    }

    /// Saves what is asked now over the view that is open, or as a new one. How a view is drawn is said
    /// only where that changes: one drawn in a way that this code doesn't know stays so.
    pub(crate) fn saves_view(&mut self, view: Option<u64>, name: String, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let now = self.open.asks.now.clone();
        let is_drawn_anew = view.is_none() | self.open.asks.draws_otherwise();
        let drawn = is_drawn_anew.then(|| now.drawn());
        let op = Op::SaveView {
            table,
            view,
            name,
            pick: Some(now.pick),
            group: now.group,
            columns: Some(now.columns.into_iter().map(hash).collect()),
            drawn,
            from: None,
        };
        self.act(op, Then::OpensView, cx);
    }
}
