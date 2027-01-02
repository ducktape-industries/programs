//! What is typed over the page before it is sent: a filter's value, a column's name and kind, and names.
use std::collections::BTreeSet;

use tables_contract::day::DayOrder;
use tables_contract::pick::Names;
use tables_contract::sheet::{self, Rulebook};
use tables_contract::{
    Cell, Column, ColumnEdit, Filter, Kind, Made, NewColumn, Offered, Op, PageRequest, Shown, Test,
    Total, ask,
};
use view::Paged;
use view::prelude::*;

use crate::asks::hash;
use crate::offers::Over;
use crate::sends::Then;
use crate::{Tables, words};

pub(crate) const FIELD: &str = "tables-form-field";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Table,
    NewView,
    View(u64),
}

/// A kind of column without what it is told besides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KindIs {
    #[default]
    Text,
    Number,
    Percent,
    Money,
    Date,
    Time,
    YesNo,
    Choice,
    Person,
    File,
    Link,
    Calculates,
}

/// In the order they are offered.
pub(crate) const KINDS: [KindIs; 12] = [
    KindIs::Text,
    KindIs::Number,
    KindIs::Money,
    KindIs::Percent,
    KindIs::Date,
    KindIs::Time,
    KindIs::YesNo,
    KindIs::Choice,
    KindIs::Person,
    KindIs::File,
    KindIs::Link,
    KindIs::Calculates,
];

impl KindIs {
    pub(crate) fn of(kind: &Kind) -> KindIs {
        match kind {
            Kind::Text | Kind::Made(_) => KindIs::Text,
            Kind::Number { .. } => KindIs::Number,
            Kind::Percent { .. } => KindIs::Percent,
            Kind::Money { .. } => KindIs::Money,
            Kind::Date { .. } => KindIs::Date,
            Kind::Time => KindIs::Time,
            Kind::YesNo => KindIs::YesNo,
            Kind::Choice => KindIs::Choice,
            Kind::Person => KindIs::Person,
            Kind::File => KindIs::File,
            Kind::Link => KindIs::Link,
            Kind::Calculates { .. } => KindIs::Calculates,
        }
    }
}

pub(crate) enum Form {
    Filter(FilterForm),
    Column(Box<ColumnForm>),
    Name(Naming, TextField),
}

pub(crate) struct FilterForm {
    /// The filter it changes, by its place.
    pub(crate) at: Option<usize>,
    pub(crate) column: u32,
    pub(crate) test: Test,
    pub(crate) value: TextField,
    /// The values beside the one that is typed, any of which passes too.
    pub(crate) others: Vec<String>,
    pub(crate) picked: BTreeSet<String>,
}

pub(crate) struct ColumnForm {
    /// The column it changes, and what that takes now.
    pub(crate) of: Option<(u32, Kind)>,
    before: Option<u32>,
    name_was: String,
    pub(crate) name: TextField,
    pub(crate) kind: KindIs,
    /// The kind somebody made that is picked in place of `kind`, and the one the column has.
    pub(crate) made: Option<Made>,
    pub(crate) had: Option<Made>,
    /// Those there are, read for as long as the form stands.
    pub(crate) kinds: Option<Paged<Made, Tables>>,
    pub(crate) currency: TextField,
    pub(crate) formula: TextField,
    pub(crate) shown: KindIs,
    pub(crate) order: DayOrder,
    /// Each choice as it is called now and as it is to be, the last one empty for one more.
    pub(crate) choices: Vec<(Option<String>, TextField)>,
}

/// Whether a test looks at words or a value typed beside it.
pub(crate) fn takes_a_value(test: Test) -> bool {
    !matches!(
        test,
        Test::Empty | Test::Filled | Test::NotFound | Test::Unread
    )
}

/// What can be asked of the cells of a column.
pub(crate) fn tests(column: &Column) -> Vec<Test> {
    let kind = &column.kind;
    let mut tests = match kind {
        Kind::Text | Kind::Link | Kind::File | Kind::Made(_) => {
            vec![Test::Has, Test::HasNot, Test::Is, Test::IsNot]
        }
        Kind::Choice | Kind::Person => vec![Test::Is, Test::IsNot],
        Kind::YesNo => vec![Test::Is],
        Kind::Date { .. } => vec![
            Test::Is,
            Test::Below,
            Test::AtMost,
            Test::Above,
            Test::AtLeast,
        ],
        Kind::Number { .. }
        | Kind::Percent { .. }
        | Kind::Money { .. }
        | Kind::Time
        | Kind::Calculates { .. } => vec![
            Test::Above,
            Test::AtLeast,
            Test::Below,
            Test::AtMost,
            Test::Is,
        ],
    };
    tests.extend([Test::Empty, Test::Filled]);
    let is_written = !matches!(kind, Kind::Calculates { .. });
    if is_written {
        tests.push(Test::NotFound);
    }
    let takes_anything = matches!(kind, Kind::Text | Kind::Calculates { .. });
    if !takes_anything | column.made().is_some() {
        tests.push(Test::Unread);
    }
    tests
}

/// Whether the value is one of a list and not typed.
pub(crate) fn picks_values(kind: &Kind) -> bool {
    matches!(kind, Kind::Choice | Kind::Person | Kind::YesNo)
}

/// Whether the column is of a kind somebody made that has a list of values. A filter offers them to tick
/// beside its field, which stays for what the list does not have.
fn offers_a_list(column: &Column) -> bool {
    column.made().is_some_and(|made| !made.offers.is_empty())
}

/// Whether the test looks for words inside a cell, where what a list calls a whole value says nothing.
fn looks_inside(test: Test) -> bool {
    matches!(test, Test::Has | Test::HasNot)
}

/// The value of a made kind's list that `word` means, read as the program reads what a cell is compared
/// with: by what the list calls it, or as a cell takes it.
fn offer_of(column: &Column, word: &str) -> Option<Offered> {
    let offers = column.made()?.offers;
    let rulebook = Rulebook::of([column]);
    let is = rulebook.read(column, word, None);
    let mut offers = offers.into_iter();
    offers.find(|offer| rulebook.read(column, &offer.value, None) == is)
}

/// How a filter writes what `word` means, where the column has other words for it: yes and no, and the
/// values of a made kind's list. "has" takes its words as they stand.
fn in_list(column: &Column, test: Test, word: &str) -> Option<String> {
    if looks_inside(test) {
        return None;
    }
    if column.kind == Kind::YesNo {
        let is = Rulebook::of([column]).read(column, word, None);
        return matches!(is, Cell::Yes(_)).then(|| sheet::text(column, &is));
    }
    offer_of(column, word).map(|offer| offer.value)
}

/// What a made kind's list calls a value.
fn called(column: &Column, value: &str) -> Option<String> {
    offer_of(column, value)?.says
}

impl Form {
    pub(crate) fn filter(column: &Column, of: Option<(usize, &Filter)>) -> Form {
        // Who ticks names means that a cell is one of them, so a kind with a list begins at "is".
        let test = match of {
            Some((_, filter)) => filter.test,
            None if offers_a_list(column) => Test::Is,
            None => tests(column)[0],
        };
        let values = of.and_then(|(_, filter)| filter.values.clone());
        let (mut picked, mut typed) = (Vec::new(), Vec::new());
        for value in values.unwrap_or_default() {
            match (picks_values(&column.kind), in_list(column, test, &value)) {
                (_, Some(listed)) => picked.push(listed),
                (true, None) => picked.push(value),
                (false, None) => typed.push(value),
            }
        }
        let mut typed = typed.into_iter();
        Form::Filter(FilterForm {
            at: of.map(|(at, _)| at),
            column: column.column,
            test,
            value: TextField::new(typed.next().unwrap_or_default()),
            others: typed.collect(),
            picked: picked.into_iter().collect(),
        })
    }

    pub(crate) fn name(naming: Naming, name: &str) -> Form {
        Form::Name(naming, TextField::new(name))
    }

    pub(crate) fn new_column(before: Option<u32>, window: &Window) -> Form {
        Form::Column(Box::new(ColumnForm {
            before,
            ..ColumnForm::of(None, &Column::default(), window)
        }))
    }

    pub(crate) fn of_column(column: &Column, window: &Window) -> Form {
        let kind = match column.made() {
            Some(made) => Kind::Made(made.number),
            None => column.kind.clone(),
        };
        Form::Column(Box::new(ColumnForm::of(
            Some((column.column, kind)),
            column,
            window,
        )))
    }
}

impl ColumnForm {
    fn of(of: Option<(u32, Kind)>, column: &Column, window: &Window) -> ColumnForm {
        let (mut currency, mut formula) = (String::new(), String::new());
        let mut shown = KindIs::Number;
        let mut order = DayOrder::default();
        match &column.kind {
            Kind::Money { currency: code } => currency.clone_from(code),
            Kind::Date { order: said } => order = said.unwrap_or_default(),
            Kind::Calculates {
                formula: written,
                shown: how,
            } => {
                formula.clone_from(written);
                shown = match how {
                    None | Some(Shown::Number { .. }) => KindIs::Number,
                    Some(Shown::Percent { .. }) => KindIs::Percent,
                    Some(Shown::Money { currency: code }) => {
                        currency.clone_from(code);
                        KindIs::Money
                    }
                };
            }
            _ => {}
        }
        if currency.is_empty() {
            currency = sheet::money_of(&window.locale()).to_owned();
        }
        let offered = column.choices.iter().filter(|choice| !choice.removed);
        let choices = offered.map(|choice| {
            let field = TextField::new(&choice.name);
            (Some(choice.name.clone()), field)
        });
        ColumnForm {
            of,
            before: None,
            name_was: column.name.clone(),
            name: TextField::new(&column.name),
            kind: KindIs::of(&column.kind),
            made: column.made(),
            had: column.made(),
            kinds: None,
            currency: TextField::new(currency),
            formula: TextField::new(formula),
            shown,
            order,
            choices: choices.chain([(None, TextField::default())]).collect(),
        }
    }

    pub(crate) fn is_of(&self, kind: KindIs) -> bool {
        self.made.is_none() & (self.kind == kind)
    }

    /// There is always one more line to write a choice in.
    pub(crate) fn has_a_line_left(&mut self) {
        let is_full = (self.choices.last()).is_none_or(|(_, field)| !field.is_blank());
        if is_full {
            self.choices.push((None, TextField::default()));
        }
    }

    pub(crate) fn takes(&self) -> Kind {
        if let Some(made) = &self.made {
            return Kind::Made(made.number);
        }
        let of = self.of.as_ref().map(|(_, kind)| kind);
        let places = match of {
            Some(Kind::Number { places } | Kind::Percent { places }) => *places,
            _ => None,
        };
        let currency = || self.currency.text().trim().to_uppercase();
        let was = match of {
            Some(Kind::Calculates { shown, .. }) => shown.clone(),
            _ => None,
        };
        match self.kind {
            KindIs::Text => Kind::Text,
            KindIs::Number => Kind::Number { places },
            KindIs::Percent => Kind::Percent { places },
            KindIs::Money => Kind::Money {
                currency: currency(),
            },
            KindIs::Date => Kind::Date {
                order: Some(self.order),
            },
            KindIs::Time => Kind::Time,
            KindIs::YesNo => Kind::YesNo,
            KindIs::Choice => Kind::Choice,
            KindIs::Person => Kind::Person,
            KindIs::File => Kind::File,
            KindIs::Link => Kind::Link,
            KindIs::Calculates => Kind::Calculates {
                formula: self.formula.text().trim().to_owned(),
                shown: match (self.shown, was) {
                    (KindIs::Money, _) => Some(Shown::Money {
                        currency: currency(),
                    }),
                    (KindIs::Percent, was @ Some(Shown::Percent { .. })) => was,
                    (KindIs::Percent, _) => Some(Shown::Percent { places: None }),
                    (_, was @ Some(Shown::Number { .. })) => was,
                    _ => None,
                },
            },
        }
    }

    /// The choices that are new, called otherwise and no longer offered.
    fn choices_changed(&self) -> Vec<ColumnEdit> {
        let edits = self.choices.iter().filter_map(|(was, field)| {
            let name = field.text().trim().to_owned();
            match (was, name.is_empty()) {
                (None, true) => None,
                (None, false) => Some(ColumnEdit::AddChoice(name)),
                (Some(was), true) => Some(ColumnEdit::RemoveChoice(was.clone())),
                (Some(was), false) => {
                    let choice = was.clone();
                    (*was != name).then_some(ColumnEdit::NameChoice { choice, name })
                }
            }
        });
        edits.collect()
    }
}

/// The kinds that somebody made here and that are offered, the one made last first.
pub(crate) fn kinds_made(cx: &mut Context<Tables>) -> Paged<Made, Tables> {
    Paged::new(
        |reading, after| {
            let page = PageRequest::resume(after, crate::PAGE);
            let offered = Some(true);
            let kinds = reading.host().query(ask::Kinds { offered, page });
            async move {
                let kinds = kinds.await?;
                let read = kinds.items.iter().filter_map(|kind| kind.read());
                Ok((read.collect(), kinds.next))
            }
        },
        |view| view.column_form()?.kinds.as_mut(),
        cx,
    )
}

impl Tables {
    pub(crate) fn filter_form(&mut self) -> Option<&mut FilterForm> {
        match &mut self.over {
            Some(Over::Form {
                form: Form::Filter(form),
                ..
            }) => Some(form),
            _ => None,
        }
    }

    pub(crate) fn column_form(&mut self) -> Option<&mut ColumnForm> {
        match &mut self.over {
            Some(Over::Form {
                form: Form::Column(form),
                ..
            }) => Some(form),
            _ => None,
        }
    }

    /// What the cells of a column can be picked from: its choices, yes and no, or whoever stands in it.
    pub(crate) fn values_of(&self, column: &Column) -> Vec<(String, String)> {
        match column.kind {
            Kind::YesNo => [("yes", say!(yes)), ("no", say!(no))]
                .map(|(value, words)| {
                    let named = called(column, value).unwrap_or_else(|| words.to_owned());
                    (value.to_owned(), named)
                })
                .into(),
            Kind::Choice => {
                let offered = column.choices.iter();
                let names = offered.map(|choice| (choice.name.clone(), choice.name.clone()));
                names.collect()
            }
            Kind::Person => {
                let cells = self.open.rows.keys();
                let people = cells.filter_map(|row| match self.open.cell(*row, column.column) {
                    Cell::Person(account) => Some(account),
                    _ => None,
                });
                let people: BTreeSet<u64> = people.collect();
                let said = |account: u64| (format!("<@{account}>"), self.named(account));
                people.into_iter().map(said).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Why what is typed can't be asked, before it is.
    pub(crate) fn problem(&self, form: &Form) -> Option<String> {
        let table = self.open.table()?;
        let names = Names {
            columns: &table.columns,
            gone: &table.gone,
        };
        match form {
            Form::Column(form) => {
                let name = form.name.text().trim().to_owned();
                let own = form.of.as_ref().map(|(column, _)| *column);
                if names.is_taken(&name, own) {
                    return Some(say!(a_column_has_that_name, name));
                }
                let formula = form.formula.text();
                let is_asked = form.is_of(KindIs::Calculates) & !formula.trim().is_empty();
                is_asked.then(|| names.formula_numbered(&formula).err())?
            }
            Form::Filter(form) => {
                let column = self.open.column(form.column)?;
                let is_typed =
                    takes_a_value(form.test) & !picks_values(&column.kind) & form.has_a_value();
                let pick = tables_contract::Pick {
                    filters: Some(vec![form.filter(column)]),
                    ..Default::default()
                };
                let numbered = sheet::Sheet::of(&self.open.columns, self.today);
                let working = Names {
                    columns: &self.open.columns,
                    gone: &self.open.gone,
                };
                is_typed.then(|| numbered.picked(working, &[&pick]).err())?
            }
            Form::Name(..) => None,
        }
    }

    pub(crate) fn is_whole(&self, form: &Form) -> bool {
        let is_said = |field: &TextField| !field.is_blank();
        let has_all = match form {
            Form::Name(_, name) => is_said(name),
            Form::Column(form) => {
                let has_a_formula = is_said(&form.formula) | !form.is_of(KindIs::Calculates);
                is_said(&form.name) & has_a_formula
            }
            Form::Filter(form) => form.has_a_value() | !takes_a_value(form.test),
        };
        has_all & self.problem(form).is_none()
    }

    pub(crate) fn sends_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Over::Form { form, is_out }) = self.over.take() else {
            return;
        };
        let may_go = self.is_whole(&form) & !is_out;
        if !may_go {
            self.over = Some(Over::Form { form, is_out });
            return cx.notify();
        }
        self.said = None;
        match &form {
            Form::Filter(form) => {
                if let Some(column) = self.open.column(form.column).cloned() {
                    self.open.asks.now.filter_by(form.at, form.filter(&column));
                }
                window.focus(crate::at::GRID);
                return self.asks_otherwise(cx);
            }
            Form::Column(form) => self.sends_column(form, cx),
            Form::Name(naming, name) => {
                let name = name.text().trim().to_owned();
                self.sends_name(*naming, name, cx);
            }
        }
        if self.sends.is_out() {
            self.over = Some(Over::Form { form, is_out: true });
        }
        cx.notify();
    }

    fn sends_name(&mut self, naming: Naming, name: String, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        match naming {
            Naming::Table => self.act(
                Op::Rename {
                    table,
                    name,
                    from: None,
                },
                Then::Nothing,
                cx,
            ),
            Naming::NewView => self.saves_view(None, name, cx),
            Naming::View(view) => self.saves_view(Some(view), name, cx),
        }
    }

    fn sends_column(&mut self, form: &ColumnForm, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let name = form.name.text().trim().to_owned();
        let kind = form.takes();
        let Some((column, was)) = &form.of else {
            let typed = form.choices.iter().map(|(_, field)| field.text());
            let typed = typed.map(|name| name.trim().to_owned());
            let choices: Vec<String> = typed.filter(|name| !name.is_empty()).collect();
            let sums = matches!(kind, Kind::Money { .. } | Kind::Number { .. });
            let column = NewColumn {
                name,
                choices: form.is_of(KindIs::Choice).then_some(choices),
                kind: Some(kind),
                total: sums.then_some(Total::Sum),
            };
            let op = Op::AddColumn {
                table,
                column,
                before: form.before.map(hash),
                from: None,
            };
            return self.act(op, Then::ShowsColumn, cx);
        };
        if name != form.name_was {
            self.edits(*column, ColumnEdit::Name(name), cx);
        }
        if kind != *was {
            let choices = None;
            self.edits(*column, ColumnEdit::Kind { kind, choices }, cx);
        }
        if form.is_of(KindIs::Choice) {
            for edit in form.choices_changed() {
                self.edits(*column, edit, cx);
            }
        }
    }
}

impl FilterForm {
    /// Whether its value is typed into a field, and not picked from what the column takes.
    pub(crate) fn is_typed(&self, kind: &Kind) -> bool {
        takes_a_value(self.test) & !picks_values(kind)
    }

    /// Whether the values of the column's list stand to be ticked beside the field.
    pub(crate) fn shows_list(&self, column: &Column) -> bool {
        offers_a_list(column) & !looks_inside(self.test)
    }

    /// What is ticked, which "has" leaves aside until the test is one of whole values again.
    fn ticked(&self) -> impl Iterator<Item = String> {
        let is_asked = !looks_inside(self.test);
        self.picked.iter().filter(move |_| is_asked).cloned()
    }

    fn has_a_value(&self) -> bool {
        !self.value.is_blank() | !self.others.is_empty() | self.ticked().next().is_some()
    }

    /// Puts what is typed beside the others and leaves the field for one more.
    pub(crate) fn takes_another(&mut self) {
        let typed = self.value.text().trim().to_owned();
        let is_new = !typed.is_empty() & !self.others.contains(&typed);
        self.others.extend(is_new.then_some(typed));
        self.value = TextField::default();
    }

    pub(crate) fn filter(&self, column: &Column) -> Filter {
        let values = match (takes_a_value(self.test), picks_values(&column.kind)) {
            (false, _) => None,
            (true, true) => Some(self.ticked().collect()),
            (true, false) => {
                let typed = Some(self.value.text().trim().to_owned());
                let typed = typed.filter(|typed| !typed.is_empty());
                Some(
                    self.ticked()
                        .chain(typed)
                        .chain(self.others.clone())
                        .collect(),
                )
            }
        };
        Filter {
            column: hash(self.column),
            test: self.test,
            values,
        }
    }
}

/// A filter as a sentence says it: "City is Auckland".
pub(crate) fn said(view: &Tables, filter: &Filter) -> String {
    let number = crate::asks::number_of(&filter.column);
    let Some(column) = number.and_then(|number| view.open.column(number)) else {
        return String::new();
    };
    let values = filter.values.iter().flatten();
    let values = values.map(|value| {
        let listed = in_list(column, filter.test, value);
        if let Some(name) = listed.as_deref().and_then(|listed| called(column, listed)) {
            return name;
        }
        let value = listed.as_deref().unwrap_or(value);
        match (&column.kind, sheet::person(value)) {
            (Kind::Person, Some(account)) => view.named(account),
            (Kind::Date { order }, _) => words::span(value, order.unwrap_or_default(), view.today),
            (Kind::YesNo, _) if value == "yes" => say!(yes).to_owned(),
            (Kind::YesNo, _) if value == "no" => say!(no).to_owned(),
            _ => value.to_owned(),
        }
    });
    let values: Vec<String> = values.collect();
    words::filter(column, filter.test, &values)
}
