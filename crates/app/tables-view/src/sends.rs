//! What a person did, sent as ops one after another in the order it was done. Cells typed while an op is
//! out join the write that waits, so typing down a column makes few ops, and two writes to one cell never
//! land in the wrong order. An op whose answer was lost is out until it is known what became of it.
use std::collections::VecDeque;

use tables_contract::{Column, Contract, Kind, Landed, NewColumn, Op, PROGRAM, Put, PutRow, Test};
use view::host::Ended;
use view::methods::Submit;
use view::prelude::*;
use view::sentence::in_english;

use crate::asks::hash;
use crate::{Route, Tables};

/// A cell to write: its row, its column and the words.
type Wrote = (u64, u32, String);

enum Act {
    Write {
        table: u64,
        cells: Vec<Wrote>,
    },
    /// A row begun here, under the number it goes by until it has one.
    Begin {
        table: u64,
        draft: u64,
        cells: Vec<(u32, String)>,
    },
    Op {
        op: Box<Op>,
        then: Then,
    },
}

/// What follows once an op went through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    Nothing,
    /// Says so, with a way to take it back.
    Says(String),
    OpensTable,
    /// The row it added.
    OpensRow,
    /// The view it saved is the one that is open.
    OpensView,
    /// The table is gone, and the list is where it was opened from.
    OpensList(String),
}

#[derive(Default)]
pub(crate) struct Sends {
    waiting: VecDeque<Act>,
    out: Option<Out>,
    /// How many rows were begun here, whichever table was open. Each goes by a number of its own until
    /// it has one, and none is used again, since its op outlives the table's page.
    begun: u64,
}

struct Out {
    act: Act,
    _answer: Task<()>,
}

impl Act {
    fn op(&self, today: Option<String>) -> Op {
        match self {
            Act::Op { op, .. } => Op::clone(op),
            Act::Begin { table, cells, .. } => Op::Add {
                table: *table,
                columns: cells.iter().map(|(column, _)| hash(*column)).collect(),
                rows: vec![cells.iter().map(|(_, to)| to.clone()).collect()],
                today,
                from: None,
            },
            Act::Write { table, cells } => {
                let mut rows: Vec<PutRow> = Vec::new();
                for (row, column, to) in cells {
                    let put = Put {
                        column: hash(*column),
                        to: to.clone(),
                        ..Put::default()
                    };
                    match rows.iter_mut().find(|of| of.row == *row) {
                        Some(of) => of.cells.push(put),
                        None => rows.push(PutRow {
                            row: *row,
                            cells: vec![put],
                        }),
                    }
                }
                Op::Write {
                    table: *table,
                    rows,
                    since: None,
                    today,
                    from: None,
                }
            }
        }
    }
}

/// Sends an op and tells how it ended.
pub(crate) async fn ended(host: Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<Contract>>(op).await;
    host.ended(PROGRAM, answer).await
}

pub(crate) fn landed(ended: &Ended) -> Option<Landed> {
    match ended {
        Ended::Applied(output) => abi::open::read(output),
        _ => None,
    }
}

fn put<K: PartialEq>(cells: &mut Vec<(K, String)>, at: K, to: String) {
    match cells.iter_mut().find(|(of, _)| *of == at) {
        Some((_, said)) => *said = to,
        None => cells.push((at, to)),
    }
}

impl Sends {
    /// The number the next row begun here goes by until it has one.
    pub(crate) fn draft(&self) -> u64 {
        u64::MAX - self.begun
    }

    fn begins_a_row(&mut self) -> u64 {
        let draft = self.draft();
        self.begun += 1;
        draft
    }

    fn writes(&mut self, table: u64, (row, column, to): Wrote) {
        let begun = self.waiting.iter_mut().find_map(|act| match act {
            Act::Begin { draft, cells, .. } if *draft == row => Some(cells),
            _ => None,
        });
        if let Some(cells) = begun {
            return put(cells, column, to);
        }
        match self.waiting.back_mut() {
            Some(Act::Write { table: of, cells }) if *of == table => {
                cells.retain(|(at, of, _)| (*at, *of) != (row, column));
                cells.push((row, column, to));
            }
            _ => {
                let cells = vec![(row, column, to)];
                self.waiting.push_back(Act::Write { table, cells });
            }
        }
    }

    /// A row begun here got its number, which what waits for it is written to.
    fn row_is(&mut self, begun: u64, row: u64) {
        for act in &mut self.waiting {
            if let Act::Write { cells, .. } = act {
                for (of, _, _) in cells {
                    if *of == begun {
                        *of = row;
                    }
                }
            }
        }
    }

    fn drops_draft(&mut self, begun: u64) {
        for act in &mut self.waiting {
            if let Act::Write { cells, .. } = act {
                cells.retain(|(of, _, _)| *of != begun);
            }
        }
        (self.waiting).retain(|act| !matches!(act, Act::Write { cells, .. } if cells.is_empty()));
    }

    pub(crate) fn is_out(&self) -> bool {
        self.out.is_some()
    }
}

impl Tables {
    pub(crate) fn act(&mut self, op: Op, then: Then, cx: &mut Context<Self>) {
        let op = Box::new(op);
        self.sends.waiting.push_back(Act::Op { op, then });
        self.send_next(cx);
    }

    /// Writes words into a cell: at once here, and as an op of its own or with others that wait.
    pub(crate) fn write(&mut self, row: u64, column: u32, to: String, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        self.said = None;
        self.open.types(row, column, to.clone(), self.today);
        self.sends.writes(table, (row, column, to));
        self.send_next(cx);
        self.rearrange(cx);
    }

    /// Begins a row with words in one of its cells, and what the filters say every row here has in it.
    pub(crate) fn begin_row(&mut self, column: u32, to: String, cx: &mut Context<Self>) -> u64 {
        let draft = self.sends.begins_a_row();
        let Some(table) = self.route.table() else {
            return draft;
        };
        self.open.begins(draft);
        self.said = None;
        let mut cells = self.words_every_row_has();
        put(&mut cells, column, to);
        for (column, to) in &cells {
            self.open.types(draft, *column, to.clone(), self.today);
        }
        self.sends.waiting.push_back(Act::Begin {
            table,
            draft,
            cells,
        });
        self.send_next(cx);
        self.rearrange(cx);
        draft
    }

    /// Adds a row with nothing in it but what the filters say, and opens it to be written in.
    pub(crate) fn adds_a_row(&mut self, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let takes_words = |column: &&Column| !matches!(column.kind, Kind::Calculates { .. });
        let first = self.open.columns.iter().find(takes_words);
        let first = first.map(|column| (column.column, String::new()));
        let mut cells = self.words_every_row_has();
        if cells.is_empty() {
            cells.extend(first);
        }
        let op = Op::Add {
            table,
            columns: cells.iter().map(|(column, _)| hash(*column)).collect(),
            rows: vec![cells.into_iter().map(|(_, to)| to).collect()],
            today: self.date_here(),
            from: None,
        };
        self.act(op, Then::OpensRow, cx);
    }

    /// Makes a table with a column to begin with.
    pub(crate) fn makes_a_table(&mut self, cx: &mut Context<Self>) {
        let column = |name: &str| NewColumn {
            name: name.to_owned(),
            ..NewColumn::default()
        };
        let op = Op::Create {
            name: in_english(|| say!(new_table).to_owned()),
            columns: in_english(|| vec![column(say!(name)), column(say!(notes))]),
            from: None,
        };
        self.act(op, Then::OpensTable, cx);
    }

    /// The columns a filter here lets one value pass in, with it: a row without it would be gone as
    /// soon as it was begun.
    fn words_every_row_has(&self) -> Vec<(u32, String)> {
        let filters = self.open.asks.now.filters().iter();
        let one = filters.filter_map(|filter| {
            let is_one = filter.test == Test::Is;
            let [value] = filter.values.as_deref()? else {
                return None;
            };
            let column = crate::asks::number_of(&filter.column)?;
            let calculates = (self.open.column(column))
                .is_none_or(|column| matches!(column.kind, Kind::Calculates { .. }));
            (is_one & !calculates).then(|| (column, value.clone()))
        });
        one.collect()
    }

    pub(crate) fn send_next(&mut self, cx: &mut Context<Self>) {
        if self.sends.out.is_some() {
            return;
        }
        let Some(act) = self.sends.waiting.pop_front() else {
            return;
        };
        let sent = ended(cx.host(), act.op(self.date_here()));
        let answer = cx.hear(sent, |view, ended, cx| {
            let Some(out) = view.sends.out.take() else {
                return;
            };
            view.answered(out.act, &ended, cx);
            view.send_next(cx);
            cx.notify();
        });
        self.sends.out = Some(Out {
            act,
            _answer: answer,
        });
        cx.notify();
    }

    fn answered(&mut self, act: Act, ended: &Ended, cx: &mut Context<Self>) {
        match (act, landed(ended)) {
            (Act::Write { table, cells }, Some(landed)) => {
                if self.route.table() == Some(table) {
                    for (row, column, to) in &cells {
                        self.open.landed(*row, *column, to, landed.change);
                    }
                }
            }
            (act @ Act::Write { .. }, None) if *ended == Ended::Lost => {
                self.sends.waiting.push_front(act);
            }
            (Act::Write { table, cells }, None) => {
                if self.route.table() == Some(table) {
                    for (row, column, to) in &cells {
                        self.open.forgets(*row, *column, to);
                    }
                }
                self.did_not_go_through(ended);
                self.rearrange(cx);
            }
            (
                Act::Begin {
                    table,
                    draft,
                    cells,
                },
                Some(landed),
            ) => {
                let row = landed.made.unwrap_or(draft);
                self.sends.row_is(draft, row);
                if self.route.table() == Some(table) {
                    self.open.row_is(draft, row);
                    for (column, to) in &cells {
                        self.open.landed(row, *column, to, landed.change);
                    }
                }
            }
            (Act::Begin { table, draft, .. }, None) => {
                self.sends.drops_draft(draft);
                if self.route.table() == Some(table) {
                    self.open.drops_draft(draft);
                }
                self.did_not_go_through(ended);
                self.rearrange(cx);
            }
            (Act::Op { op, then }, Some(landed)) => self.went_through(&op, then, &landed, cx),
            (Act::Op { .. }, None) => {
                self.over = self.over.take().map(crate::offers::Over::sent_back);
                self.did_not_go_through(ended);
            }
        }
    }

    fn did_not_go_through(&mut self, ended: &Ended) {
        let why = design::ended(ended).unwrap_or_default();
        self.refuses(why);
    }

    fn went_through(&mut self, op: &Op, then: Then, landed: &Landed, cx: &mut Context<Self>) {
        if self.over.as_ref().is_some_and(crate::offers::Over::is_busy) {
            self.over = None;
        }
        let is_still_there = self.route.table() == Some(landed.table);
        let back = Some((landed.table, landed.change)).filter(|(_, change)| *change != 0);
        match then {
            Then::Nothing => {}
            Then::Says(words) => self.says(words, back),
            Then::OpensTable => self.go(Route::Table(landed.table), cx),
            Then::OpensRow if is_still_there => {
                if let Some(row) = landed.made {
                    self.open.rows.entry(row).or_default();
                    self.go(Route::Row(landed.table, row), cx);
                }
            }
            Then::OpensView if is_still_there => {
                if let Some(view) = landed.made {
                    self.open.asks.is_saved_as(view);
                    self.go(Route::View(landed.table, view), cx);
                }
            }
            Then::OpensRow | Then::OpensView => {}
            Then::OpensList(words) => {
                if is_still_there {
                    self.go(Route::List, cx);
                }
                self.says(words, back);
            }
        }
        if matches!(op, Op::TakeBack { .. }) {
            self.says_what_stays(landed);
        }
    }

    /// Cells that somebody wrote after what was taken back stay as they are, and which ones is said.
    fn says_what_stays(&mut self, landed: &Landed) {
        let words = match landed.kept {
            0 => say!(it_is_taken_back).to_owned(),
            kept => say!(taken_back_but, cells = kept),
        };
        let back = Some((landed.table, landed.change)).filter(|(_, change)| *change != 0);
        self.says(words, back);
    }
}
