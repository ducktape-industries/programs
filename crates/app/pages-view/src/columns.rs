//! A table's columns: those its page keeps are as wide as kept, and the others share equally the room
//! the kept ones leave, never less than the design's least for words to be read in. The app lays each
//! line out by that rule, so a line is told no width of the pane, and only a table wider than its page
//! is drawn anew as the pane's edge moves. A drag of a column's edge; and how far a table wider than
//! its page is slid, with the ways it still slides, so a finger's swipe the other way is the host's,
//! and the bar that shows and moves it under a pointer.
use view::Rems;
use view::wire::Pans;

use crate::find::Place;
use crate::pointer::Pointer;
use crate::ui::across::Page;

pub(crate) const KEPT_WIDTH_UNITS_PER_REM: f32 = 100.;

/// How wide a column is, in rems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Width {
    Kept(f32),
    /// An equal share of what the kept ones leave of the room, never narrower than the least.
    Shared {
        least: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Columns(Vec<Width>);

impl Columns {
    pub(crate) fn of(count: usize, kept: &[u32], least: f32) -> Self {
        let width = |column| match kept.get(column) {
            Some(kept) => Width::Kept(*kept as f32 / KEPT_WIDTH_UNITS_PER_REM),
            None => Width::Shared { least },
        };
        Self((0..count).map(width).collect())
    }

    pub(crate) fn all_kept(widths: Vec<f32>) -> Self {
        Self(widths.into_iter().map(Width::Kept).collect())
    }

    pub(crate) fn widths(&self) -> &[Width] {
        &self.0
    }

    pub(crate) fn some_share(&self) -> bool {
        (self.0.iter()).any(|width| matches!(width, Width::Shared { .. }))
    }

    pub(crate) fn narrowest(&self) -> f32 {
        let widths = self.0.iter().map(|width| match width {
            Width::Kept(width) => *width,
            Width::Shared { least } => *least,
        });
        widths.sum()
    }

    pub(crate) fn in_a_room(&self, room: f32) -> Vec<f32> {
        let kept = |width: &Width| match width {
            Width::Kept(width) => Some(*width),
            Width::Shared { .. } => None,
        };
        let taken: f32 = self.0.iter().filter_map(kept).sum();
        let sharing = self.0.iter().filter(|width| kept(width).is_none()).count();
        let share = (room - taken) / sharing as f32;
        let widths = self.0.iter().map(|width| match width {
            Width::Kept(width) => *width,
            Width::Shared { least } => share.max(*least),
        });
        widths.collect()
    }
}

/// What a table is laid out by: its columns, how much of the words' width stands beside them, and the
/// least the lane beside it keeps.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Table {
    pub(crate) columns: Columns,
    pub(crate) beside: f32,
    pub(crate) least_lane: Rems,
}

impl Table {
    fn room_on(&self, page: Page) -> f32 {
        page.words_beside(self.least_lane) - self.beside
    }

    pub(crate) fn widths_on(&self, page: Page) -> Vec<f32> {
        self.columns.in_a_room(self.room_on(page))
    }

    pub(crate) fn slid_on(&self, page: Page, at: SlidTo) -> Slid {
        let room = self.room_on(page);
        let widths = self.columns.in_a_room(room);
        let slide = Slide::of(at.rems, &widths, room);
        let slide = match at.showing {
            Some(column) => slide.showing(column, &widths, room),
            None => slide,
        };
        Slid { slide, room }
    }
}

/// Where a table was slid to, and the column it is slid to show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SlidTo {
    pub(crate) rems: f32,
    pub(crate) showing: Option<usize>,
}

/// How far a table is slid on its page, and the room its columns have there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Slid {
    pub(crate) slide: Slide,
    pub(crate) room: f32,
}

/// Where a table slid sideways `slid` rems lands moved `by`: never before its start nor past
/// `most`, how far its columns reach past the page.
pub(crate) fn slid(slid: f32, by: f32, most: f32) -> f32 {
    (slid + by).clamp(0., most)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Slide {
    pub(crate) rems: f32,
    pub(crate) most: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slides {
    Nowhere,
    OneWay(Pans),
    EitherWay,
}

impl Slide {
    pub(crate) fn of(rems: f32, widths: &[f32], room: f32) -> Self {
        let past_the_page = widths.iter().sum::<f32>() - room;
        let narrowest_kept = 1. / KEPT_WIDTH_UNITS_PER_REM;
        let most = match past_the_page < narrowest_kept {
            true => 0.,
            false => past_the_page,
        };
        Slide {
            rems: rems.clamp(0., most),
            most,
        }
    }

    pub(crate) fn showing(self, column: usize, widths: &[f32], room: f32) -> Self {
        let starts = (widths.iter().take(column)).fold(0_f32, |sum, width| sum + width);
        let ends = starts + widths.get(column).copied().unwrap_or_default();
        Slide {
            rems: self.rems.max(ends - room).min(starts).clamp(0., self.most),
            ..self
        }
    }

    pub(crate) fn slides(self) -> Slides {
        let to_its_last_column = self.rems < self.most;
        let to_its_start = self.rems > 0.;
        match (to_its_last_column, to_its_start) {
            (false, false) => Slides::Nowhere,
            (true, false) => Slides::OneWay(Pans::Left),
            (false, true) => Slides::OneWay(Pans::Right),
            (true, true) => Slides::EitherWay,
        }
    }
}

/// The bar under a table slid sideways: its thumb is to the room what the room is to the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bar {
    pub(crate) thumb: f32,
    pub(crate) before: f32,
    pub(crate) slid_by_a_rem: f32,
}

impl Bar {
    pub(crate) fn of(slide: Slide, room: f32, shortest: f32) -> Self {
        let thumb = (room * room / (room + slide.most)).max(shortest).min(room);
        let way = (room - thumb).max(f32::EPSILON);
        Bar {
            thumb,
            before: way * slide.rems / slide.most,
            slid_by_a_rem: slide.most / way,
        }
    }
}

impl crate::Pages {
    pub(crate) fn slid_to(&self, table: u64) -> SlidTo {
        let page = &self.open_page;
        SlidTo {
            rems: page.table_x.get(&table).copied().unwrap_or_default(),
            showing: page.table_shows.get(&table).copied(),
        }
    }

    fn column_at(&self, place: Place) -> Option<usize> {
        let Place::Cell(table, cell) = place else {
            return None;
        };
        self.doc.as_ref()?.row(table)?.column_of(cell)
    }

    pub(crate) fn shows_the_cell(&mut self, place: Place) {
        if let Some(column) = self.column_at(place) {
            self.shows_column(place.row(), column);
        }
    }

    fn shows_column(&mut self, table: u64, column: usize) {
        self.open_page.table_shows.insert(table, column);
    }

    pub(crate) fn hand_on_cell(&mut self, at: Place, over: bool) {
        let under = &mut self.open_page.cell_under;
        match over {
            true => *under = Some(at),
            false => *under = under.take().filter(|under| *under != at),
        }
    }

    pub(crate) fn came_to_cell(&mut self, at: Place, within: bool, cx: crate::Cx) {
        let is_pointed = self.open_page.cell_under == Some(at);
        let (table, Some(column)) = (at.row(), self.column_at(at)) else {
            return;
        };
        let is_first_in_it = within & (self.open_page.focus.cell() != Some(at));
        if is_first_in_it {
            let line = self.line_block(at);
            self.open_page.focus.types_in(at, line);
            cx.notify();
        }
        self.keys_came_to(at, within, cx);
        let is_shown = self.open_page.table_shows.get(&table) == Some(&column);
        if within & !is_pointed & !is_shown {
            self.shows_column(table, column);
            cx.notify();
        }
    }

    pub(crate) fn drag_table(&mut self, table: u64, by: f32, slide: Slide, cx: crate::Cx) {
        self.open_page.pointer = Pointer::Up;
        self.slide_table(table, by, slide, cx);
    }

    pub(crate) fn slide_table(&mut self, table: u64, by: f32, slide: Slide, cx: crate::Cx) {
        let shown = self.open_page.table_shows.remove(&table);
        let kept = self.open_page.table_x.get(&table).copied();
        let was = match shown {
            Some(_) => slide.rems,
            None => kept.unwrap_or_default(),
        };
        let now = slid(was, by, slide.most);
        let moved = shown.is_some() | ((now - was).abs() > 0.);
        if moved {
            self.open_page.table_x.insert(table, now);
            cx.notify();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sizing {
    pub(crate) table: u64,
    pub(crate) column: usize,
    pub(crate) from: Vec<f32>,
    pub(crate) narrowest: f32,
    pub(crate) moved: f32,
}

impl Sizing {
    pub(crate) fn begun(table: u64, column: usize, from: Vec<f32>, narrowest: f32) -> Self {
        Sizing {
            table,
            column,
            from,
            narrowest,
            moved: 0.,
        }
    }

    pub(crate) fn drags(&self, other: &Sizing) -> bool {
        (self.table == other.table) & (self.column == other.column)
    }

    pub(crate) fn widths(&self) -> Vec<f32> {
        let mut widths = self.from.clone();
        if let Some(width) = widths.get_mut(self.column) {
            *width = (*width + self.moved).max(self.narrowest);
        }
        widths
    }

    pub(crate) fn kept(&self) -> Vec<u32> {
        (self.widths().into_iter())
            .map(|width| (width * KEPT_WIDTH_UNITS_PER_REM).round() as u32)
            .collect()
    }
}

#[cfg(test)]
mod tests;
