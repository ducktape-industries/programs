//! What somebody else just wrote into the rows, told once as it lands: each cell lights, and the first
//! one of each writer bears their name. One that isn't drawn as it lands is never lit, and one that
//! was scrolled away comes back as any other.
use std::collections::{BTreeMap, BTreeSet};

use tables_contract::{Cell, Row};
use view::design::Once;
use view::prelude::*;

use crate::Tables;
use crate::arranged::Line;
use crate::asks::Drawing;
use crate::held::Open;

/// A cell by its row and its column's number.
type Place = (u64, u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Lit {
    pub(crate) by: u64,
    pub(crate) change: u64,
    /// Whether it says who wrote it.
    pub(crate) is_named: bool,
}

/// What is drawn at once: the view that is open, how it draws its rows, and whether something stands
/// beside them.
type Stands = (Option<u64>, Drawing, bool);

/// Of the rows as they are drawn: as that changes the app draws every one anew, where each light would
/// play again.
#[derive(Default)]
pub(crate) struct Fresh {
    cells: BTreeMap<Place, Lit>,
    /// Those that were read and light up once every one of them is here.
    coming: BTreeMap<Place, Lit>,
    /// Which were drawn from the moment they landed, a whole row under the column nought.
    drawn: Once<(Place, u64)>,
    stands: Option<Stands>,
}

impl Fresh {
    fn lit(&self, at: Place, lit: Option<Lit>, cx: &App) -> Option<Lit> {
        lit.filter(|lit| self.drawn.plays((at, lit.change), cx))
    }

    pub(crate) fn cell(&self, row: u64, column: u32, cx: &App) -> Option<Lit> {
        let at = (row, column);
        self.lit(at, self.cells.get(&at).copied(), cx)
    }

    /// The newest in a row that is drawn as one thing.
    pub(crate) fn row(&self, row: u64, cx: &App) -> Option<Lit> {
        let cells = self.cells.range((row, 0)..=(row, u32::MAX));
        let cells = cells.map(|(_, lit)| *lit);
        let is_named = cells.clone().any(|lit| lit.is_named);
        let newest = cells.max_by_key(|lit| lit.change);
        self.lit((row, 0), newest.map(|lit| Lit { is_named, ..lit }), cx)
    }
}

impl Open {
    /// The columns whose cells are seen, or that the rows stand by.
    fn told_columns(&self) -> Vec<u32> {
        let shown = self.shown().into_iter().map(|column| column.column);
        let mut columns: Vec<u32> = shown.collect();
        let by = self.asks.now.headed_by().map(|(column, _)| column);
        columns.extend(by.filter(|by| !columns.contains(by)));
        columns
    }

    /// Hears that `by` wrote a row last, which stands here as it was before.
    pub(crate) fn hears_of(&mut self, row: u64, kept: &Row, by: u64) {
        let was = self.rows.get(&row).map(|row| row.cells.as_slice());
        let was = was.unwrap_or_default();
        let lit = Lit {
            by,
            change: kept.changed,
            is_named: false,
        };
        for column in self.told_columns() {
            let at = column as usize - 1;
            let said = |cells: &[Cell]| cells.get(at).cloned().unwrap_or_default();
            let is_new = said(was) != said(&kept.cells);
            let is_typed_here = self.on_its_way(row, column).is_some();
            if is_new & !is_typed_here {
                self.fresh.coming.insert((row, column), lit);
            }
        }
    }

    /// The rows in the order they are seen in, from the first line that is drawn.
    fn seen_rows(&self) -> Vec<u64> {
        match self.asks.now.drawn {
            Drawing::Rows => {
                let lines = self.arranged.lines.iter();
                let seen = lines.skip(self.seen.start).take(self.seen.len());
                seen.filter_map(|line| match line {
                    Line::Row { row, .. } => Some(*row),
                    Line::Head(_) | Line::New => None,
                })
                .collect()
            }
            Drawing::Board | Drawing::Calendar(_) | Drawing::Screen(_) => {
                self.arranged.order.clone()
            }
        }
    }

    /// Lights what was heard of, now that the rows stand where they are drawn next.
    pub(crate) fn lights(&mut self, cx: &App) {
        let columns = self.told_columns();
        let mut coming = std::mem::take(&mut self.fresh.coming);
        let mut named = BTreeSet::new();
        for row in self.seen_rows() {
            for column in &columns {
                if let Some(lit) = coming.get_mut(&(row, *column)) {
                    lit.is_named = named.insert(lit.by);
                }
            }
        }
        let was = std::mem::take(&mut self.fresh);
        let mut cells = was.cells;
        cells.retain(|at, lit| {
            let is_drawn = |at: Place| was.drawn.plays((at, lit.change), cx);
            is_drawn(*at) | is_drawn((at.0, 0))
        });
        cells.extend(coming);
        let drawn = Once::default();
        for (at, lit) in &cells {
            drawn.plays((*at, lit.change), cx);
            drawn.plays(((at.0, 0), lit.change), cx);
        }
        self.fresh = Fresh {
            cells,
            drawn,
            stands: was.stands,
            ..Fresh::default()
        };
    }
}

impl Tables {
    /// Lets go of what is lit where the rows are about to be drawn anew.
    pub(crate) fn settles_lights(&mut self) {
        let open = &mut self.open;
        let stands = Some((open.asks.view, open.asks.now.drawn, open.side.is_some()));
        if open.fresh.stands != stands {
            open.fresh = Fresh {
                stands,
                ..Fresh::default()
            };
        }
    }
}
