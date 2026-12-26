//! A table's column widths: those its page keeps, as kept, else an equal share of the room the
//! kept ones leave, never less than the design's least for words to be read in; a drag; and how far
//! a table wider than its page is slid, with the ways it still slides, so a finger's swipe the
//! other way is the host's, and the bar that shows and moves it under a pointer.
use view::wire::Pans;

use crate::find::Place;
use crate::pointer::Pointer;

pub(crate) const KEPT_WIDTH_UNITS_PER_REM: f32 = 100.;

pub(crate) fn widths(count: usize, kept: &[u32], room: f32, least: f32) -> Vec<f32> {
    let held: Vec<Option<f32>> = (0..count)
        .map(|column| Some(*kept.get(column)? as f32 / KEPT_WIDTH_UNITS_PER_REM))
        .collect();
    let taken: f32 = held.iter().flatten().sum();
    let open = held.iter().filter(|held| held.is_none()).count();
    let share = ((room - taken) / open as f32).max(least);
    (held.into_iter())
        .map(|held| held.unwrap_or(share))
        .collect()
}

/// Where a table slid sideways `slid` rems lands moved `by`: never before its start nor past
/// `most`, how far its columns reach past the page.
pub(crate) fn slid(slid: f32, by: f32, most: f32) -> f32 {
    (slid + by).clamp(0., most)
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
