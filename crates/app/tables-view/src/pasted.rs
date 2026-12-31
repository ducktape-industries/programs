//! Cells copied from a sheet, pasted into the cell a person is in: over the cells to the right of it and
//! under it, and into new rows where the table ends. All of it shows at once, goes out in lots, and one
//! press takes the whole of it back. What a file brings into a table that is there goes the same way.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use table_files::copied;
use tables_contract::{Column, ColumnEdit, Kind, Landed, Op, PutRow};
use view::host::{Ended, Error};
use view::methods::{ClipboardFiles, FileRelease, Pasted};
use view::prelude::*;

use crate::arranged::Line;
use crate::asks::hash;
use crate::at::{Among, At, Takes, takes};
use crate::file::ROWS_AT_ONCE;
use crate::sends::{Cells, put_rows};
use crate::{Said, Tables};

/// About how many cells one op writes over.
const CELLS_AT_ONCE: usize = 5_000;

/// What a file brings into a table: other words for cells that are there, and rows it has none of.
pub(crate) struct Brought {
    /// What columns of choices are to offer beside what they do.
    pub(crate) choices: BTreeMap<u32, Vec<String>>,
    pub(crate) over: Vec<(u64, Vec<(u32, String)>)>,
    /// The columns that each new row has words for.
    pub(crate) columns: Vec<u32>,
    pub(crate) new: Vec<Vec<String>>,
}

/// What one op brings of what was pasted, or of a file.
enum Lot {
    Choices {
        column: u32,
        offered: Vec<String>,
    },
    Over(Cells),
    /// New rows, each under the number it goes by here until it has one.
    New {
        drafts: Vec<u64>,
        columns: Vec<u32>,
        rows: Vec<Vec<String>>,
    },
}

/// What came of a paste so far.
#[derive(Default)]
struct Came {
    changes: Vec<u64>,
    over: u64,
    new: u64,
    unread: u64,
    /// Cells right of the last column.
    left_out: u64,
    is_of_a_file: bool,
}

/// What was pasted at once, one lot of it on its way.
pub(crate) struct Paste {
    table: u64,
    lot: Lot,
    then: VecDeque<Lot>,
    came: Came,
}

impl Lot {
    fn is_empty(&self) -> bool {
        match self {
            Lot::Choices { offered, .. } => offered.is_empty(),
            Lot::Over(cells) => cells.is_empty(),
            Lot::New { rows, .. } => rows.is_empty(),
        }
    }

    fn over(&mut self) -> Option<&mut Cells> {
        match self {
            Lot::Over(cells) => Some(cells),
            Lot::Choices { .. } | Lot::New { .. } => None,
        }
    }
}

impl Came {
    fn said(&self) -> String {
        let over = match self.is_of_a_file {
            true => say!(changed_rows, rows = self.over),
            false => say!(pasted_over, rows = self.over),
        };
        let said = [
            (self.over > 0).then_some(over),
            (self.new > 0).then(|| say!(pasted_new, rows = self.new)),
            (self.unread > 0).then(|| say!(pasted_unread, cells = self.unread)),
            (self.left_out > 0).then(|| say!(pasted_left_out, cells = self.left_out)),
        ];
        let said: Vec<String> = said.into_iter().flatten().collect();
        said.join(" ")
    }
}

impl Paste {
    pub(crate) fn op(&self, today: Option<String>) -> Op {
        let (table, from) = (self.table, None);
        match &self.lot {
            Lot::Choices { column, offered } => {
                let (kind, choices) = (Kind::Choice, Some(offered.clone()));
                Op::EditColumn {
                    table,
                    column: hash(*column),
                    edit: ColumnEdit::Kind { kind, choices },
                    from,
                }
            }
            Lot::Over(cells) => {
                let rows: Vec<PutRow> = put_rows(cells);
                Op::Write {
                    table,
                    rows,
                    since: None,
                    today,
                    from,
                }
            }
            Lot::New { columns, rows, .. } => Op::Add {
                table,
                columns: columns.iter().copied().map(hash).collect(),
                rows: rows.clone(),
                today,
                from,
            },
        }
    }

    /// The cells it writes over, of every lot that has not landed.
    pub(crate) fn over(&mut self) -> impl Iterator<Item = &mut Cells> {
        let lots = std::iter::once(&mut self.lot).chain(&mut self.then);
        lots.filter_map(Lot::over)
    }

    /// Lets go of what it would write into rows that are never begun, and says whether anything is left.
    pub(crate) fn drops_drafts(&mut self, drafts: &BTreeSet<u64>) -> bool {
        for cells in self.over() {
            cells.retain(|(row, _), _| !drafts.contains(row));
        }
        self.then.retain(|lot| !lot.is_empty());
        if self.lot.is_empty() {
            let Some(next) = self.then.pop_front() else {
                return false;
            };
            self.lot = next;
        }
        true
    }
}

impl Tables {
    /// Asks for what was copied, for the cell a person is in.
    pub(crate) fn pastes(&mut self, cx: &mut Context<Self>) {
        let Some(at) = &self.open.at else {
            return;
        };
        let into = (self.open.named_by(at.row), at.column);
        let pasted = cx.host().ask::<ClipboardFiles>(());
        cx.spawn(async move |this, cx| {
            let pasted = pasted.await;
            let _ = this.update_in(cx, |view, window, cx| {
                view.pasted(into, pasted, window, cx);
            });
        })
        .detach();
    }

    /// One value goes among the words of the cell, as anywhere, and so does everything pasted into
    /// words that are being typed.
    fn pasted(
        &mut self,
        into: (u64, u32),
        pasted: Result<Pasted, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Pasted { files, text } = match pasted {
            Ok(pasted) => pasted,
            Err(refused) => {
                self.refuses(design::sentence(&refused));
                return cx.notify();
            }
        };
        if !files.is_empty() {
            let files = files.iter().map(|file| file.file).collect();
            cx.host().notify::<FileRelease>(files);
        }
        let at = self.open.at.as_ref();
        let at = at.filter(|at| (self.open.named_by(at.row), at.column) == into);
        let Some(at) = at.filter(|_| !text.is_empty()) else {
            return;
        };
        let copied = copied(&text);
        let is_one = matches!(&copied[..], [row] if row.len() == 1);
        let takes_words = matches!(at.takes, Takes::Words | Takes::One);
        match (takes_words, is_one) {
            (true, true) => window.dispatch(self.puts_among_the_words(at, &copied)),
            (true, false) if at.has_typed() => {
                window.dispatch(self.puts_among_the_words(at, &copied));
            }
            (false, true) if at.takes == Takes::Nothing => {}
            _ => self.spreads(copied, window, cx),
        }
    }

    /// Puts all that was copied where the caret is, on one line.
    fn puts_among_the_words(&self, at: &At, copied: &[Vec<String>]) -> view::wire::WidgetCommand {
        let words: Vec<&str> = copied.iter().flatten().map(String::as_str).collect();
        let words = words.join(" ").replace('\n', " ");
        let selection = at.field.selection();
        let caret = selection.start + words.len();
        let field = ElementId::Name(self.id_of_written(at).into());
        at.field.replace(field, selection, words, None, caret)
    }

    /// Writes rows of cells from the cell a person is in to the right and down, over the rows as they
    /// stand here. What a column of formulas would get is left out, since it works its cells out.
    fn spreads(&mut self, copied: Vec<Vec<String>>, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(at), Some(table)) = (&self.open.at, self.route.table()) else {
            return;
        };
        let here = (at.row, at.column);
        let shown = self.open.shown();
        let from = shown.iter().position(|of| of.column == here.1);
        let into = |of: &&Column| (takes(of) != Takes::Nothing).then_some(of.column);
        let into: Vec<Option<u32>> = (shown.iter().skip(from.unwrap_or_default()))
            .map(into)
            .collect();
        let beyond = copied.iter().flat_map(|row| row.iter().skip(into.len()));
        let left_out = beyond.filter(|words| !words.trim().is_empty()).count() as u64;
        let lines = self.open.arranged.lines.iter();
        let is_here = |line: &&Line| matches!(line, Line::Row { row, .. } if *row == here.0);
        let under = lines.skip_while(|line| !is_here(line));
        let stands = under.filter_map(|line| match line {
            Line::Row { row, .. } => Some(*row),
            Line::Head(_) | Line::New => None,
        });
        let rows: Vec<u64> = stands.take(copied.len()).collect();
        let (over, new) = copied.split_at(rows.len());
        let mut lots = self.writes_over(&rows, over, &into);
        lots.extend(self.begins_rows(new, &into));
        let came = Came {
            left_out,
            ..Came::default()
        };
        if self.send_lots(table, lots, came, cx) {
            self.enter(here, Among::Rows, true, window, cx);
            self.rearrange(cx);
        }
    }

    /// Whether there was anything to send.
    fn send_lots(
        &mut self,
        table: u64,
        mut lots: VecDeque<Lot>,
        came: Came,
        cx: &mut Context<Self>,
    ) -> bool {
        lots.retain(|lot| !lot.is_empty());
        let Some(lot) = lots.pop_front() else {
            return false;
        };
        self.said = None;
        let paste = Paste {
            table,
            lot,
            then: lots,
            came,
        };
        self.sends_paste(paste, cx);
        true
    }

    /// Writes what a file brings into the table that is open: a choice there is none of yet first, since
    /// the cells that say it come after.
    pub(crate) fn brings(&mut self, brought: Brought, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let choices = brought.choices.into_iter();
        let choices = choices.map(|(column, offered)| Lot::Choices { column, offered });
        let mut lots: VecDeque<Lot> = choices.collect();
        let mut cells = Cells::new();
        for (row, to) in brought.over {
            for (column, to) in to {
                self.open.types(row, column, to.clone(), self.today);
                cells.insert((row, column), to);
            }
            if cells.len() >= CELLS_AT_ONCE {
                lots.push_back(Lot::Over(std::mem::take(&mut cells)));
            }
        }
        lots.push_back(Lot::Over(cells));
        lots.extend(self.begins(&brought.columns, &brought.new));
        let came = Came {
            is_of_a_file: true,
            ..Came::default()
        };
        self.send_lots(table, lots, came, cx);
        self.rearrange(cx);
    }

    fn writes_over(
        &mut self,
        rows: &[u64],
        words: &[Vec<String>],
        into: &[Option<u32>],
    ) -> VecDeque<Lot> {
        let widest = words.iter().map(Vec::len).max().unwrap_or(1);
        let at_once = (CELLS_AT_ONCE / widest.clamp(1, CELLS_AT_ONCE)).max(1);
        let mut lots = VecDeque::new();
        for (rows, words) in rows.chunks(at_once).zip(words.chunks(at_once)) {
            let mut cells = Cells::new();
            for (row, words) in rows.iter().zip(words) {
                for (column, to) in into.iter().zip(words) {
                    if let Some(column) = column {
                        self.open.types(*row, *column, to.clone(), self.today);
                        cells.insert((*row, *column), to.clone());
                    }
                }
            }
            lots.push_back(Lot::Over(cells));
        }
        lots
    }

    /// Begins a row for each that has any words, with what the filters say every row here has.
    fn begins_rows(&mut self, words: &[Vec<String>], into: &[Option<u32>]) -> VecDeque<Lot> {
        let widest = words.iter().map(Vec::len).max().unwrap_or_default();
        let own = into.iter().enumerate().take(widest);
        let own: Vec<(usize, u32)> = own
            .filter_map(|(at, column)| Some((at, (*column)?)))
            .collect();
        let mut every = self.words_every_row_has();
        every.retain(|(column, _)| own.iter().all(|(_, of)| of != column));
        let own_columns = own.iter().map(|(_, column)| *column);
        let columns: Vec<u32> = own_columns
            .chain(every.iter().map(|(column, _)| *column))
            .collect();
        let of_row = |words: &Vec<String>| -> Vec<String> {
            let word = |(at, _): &(usize, u32)| words.get(*at).cloned().unwrap_or_default();
            own.iter().map(word).collect()
        };
        let has_words = |row: &Vec<String>| row.iter().any(|words| !words.trim().is_empty());
        let rows: Vec<Vec<String>> = (words.iter().map(of_row).filter(has_words))
            .map(|mut row| {
                row.extend(every.iter().map(|(_, to)| to.clone()));
                row
            })
            .collect();
        self.begins(&columns, &rows)
    }

    /// Shows new rows at once, each under the number it goes by until it has one.
    fn begins(&mut self, columns: &[u32], rows: &[Vec<String>]) -> VecDeque<Lot> {
        let mut lots = VecDeque::new();
        for rows in rows.chunks(ROWS_AT_ONCE) {
            let mut drafts = Vec::new();
            for words in rows {
                let draft = self.sends.begins_a_row();
                self.open.begins(draft);
                for (column, to) in columns.iter().zip(words) {
                    self.open.types(draft, *column, to.clone(), self.today);
                }
                drafts.push(draft);
            }
            lots.push_back(Lot::New {
                drafts,
                columns: columns.to_vec(),
                rows: rows.to_vec(),
            });
        }
        lots
    }

    pub(crate) fn paste_landed(&mut self, paste: Paste, landed: &Landed) {
        let Paste {
            table,
            lot,
            mut then,
            mut came,
        } = paste;
        let is_here = self.route.table() == Some(table);
        let says_of_cells = !matches!(lot, Lot::Choices { .. });
        match lot {
            Lot::Choices { .. } => {}
            Lot::Over(cells) => {
                let rows: BTreeSet<u64> = cells.keys().map(|(row, _)| *row).collect();
                came.over += rows.len() as u64;
                for ((row, column), to) in cells.iter().filter(|_| is_here) {
                    self.open.landed(*row, *column, to, landed.change);
                }
            }
            Lot::New {
                drafts,
                columns,
                rows,
            } => {
                came.new += rows.len() as u64;
                let first = landed.made.unwrap_or_default();
                let numbers: BTreeMap<u64, u64> = drafts.into_iter().zip(first..).collect();
                self.sends.rows_are(&numbers);
                if is_here {
                    self.open.rows_are(&numbers);
                    for (row, words) in (first..).zip(&rows) {
                        for (column, to) in columns.iter().zip(words) {
                            self.open.landed(row, *column, to, landed.change);
                        }
                    }
                }
            }
        }
        came.unread += landed.unread * u64::from(says_of_cells);
        let change = Some(landed.change).filter(|change| *change != 0);
        came.changes.extend(change);
        match then.pop_front() {
            Some(lot) => self.sends.goes_on(Paste {
                table,
                lot,
                then,
                came,
            }),
            None if is_here => self.said = what_came(table, came, None),
            None => {}
        }
    }

    /// What has not landed is let go of, and what has can still be taken back.
    pub(crate) fn paste_refused(&mut self, paste: Paste, ended: &Ended, cx: &mut Context<Self>) {
        let Paste {
            table,
            lot,
            then,
            came,
        } = paste;
        let is_here = self.route.table() == Some(table);
        let mut dropped = BTreeSet::new();
        for lot in std::iter::once(lot).chain(then) {
            match lot {
                Lot::Over(cells) => {
                    for ((row, column), to) in cells.iter().filter(|_| is_here) {
                        self.open.forgets(*row, *column, to);
                    }
                }
                Lot::New { drafts, .. } => dropped.extend(drafts),
                Lot::Choices { .. } => {}
            }
        }
        self.sends.drops_drafts(&dropped);
        if is_here {
            self.open.drops_drafts(&dropped);
            self.stays_where_it_can(&dropped);
            self.open.arrange(self.today);
        }
        if let Some(why) = design::ended(ended) {
            self.said = what_came(table, came, Some(why));
        }
        cx.notify();
    }

    /// The cell a person is in says again what it holds, or is gone with its row.
    fn stays_where_it_can(&mut self, dropped: &BTreeSet<u64>) {
        let at = self.open.at.take();
        self.open.at = at.filter(|at| !dropped.contains(&at.row));
        if self.open.at.as_ref().is_some_and(|at| !at.has_typed()) {
            self.says_anew();
        }
    }
}

fn what_came(table: u64, came: Came, refused: Option<String>) -> Option<Said> {
    let is_refusal = refused.is_some();
    let words = [Some(came.said()), refused].into_iter().flatten();
    let words: Vec<String> = words.filter(|words| !words.is_empty()).collect();
    let said = Said {
        words: words.join(" "),
        is_refusal,
        back: Some((table, came.changes)).filter(|(_, changes)| !changes.is_empty()),
    };
    Some(said).filter(|said| !said.words.is_empty())
}
