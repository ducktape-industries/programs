//! A card carried by the pointer to another place: a column of a board, a day of a calendar. Let go there,
//! the cell that says where it stands is written, and let go anywhere else it goes back. By keys the same
//! cell is written among the fields of its row.
use tables_contract::day::Day;
use tables_contract::{Cell, Kind};
use view::Point;
use view::prelude::*;

use crate::Tables;
use crate::asks::Drawing;
use crate::board::takes_cards;
use crate::month::{A_WEEK, Month};

/// How far the pointer may stray while a press is still one.
const A_PRESS_STRAYS: f32 = 3.;

pub(crate) struct Carried {
    pub(crate) row: u64,
    /// The place it was taken from.
    from: usize,
    pressed: Point<Pixels>,
    pointer: Point<Pixels>,
    /// Where it was drawn as it was pressed.
    pub(crate) drawn: Option<Bounds<Pixels>>,
    is_lifted: bool,
}

impl Carried {
    /// Where it is drawn now.
    pub(crate) fn at(&self) -> Option<Bounds<Pixels>> {
        let drawn = self.drawn?;
        let origin = drawn.origin + (self.pointer - self.pressed);
        Some(Bounds {
            origin,
            size: drawn.size,
        })
    }
}

/// The card under a pressed pointer, and where the places are that it can be put down at.
#[derive(Default)]
pub(crate) struct Carry {
    pub(crate) held: Option<Carried>,
    /// What the places fill, each as large as the others, those out of sight too.
    pub(crate) field: Option<Bounds<Pixels>>,
    /// The part of the page they are seen in.
    pub(crate) seen: Option<Bounds<Pixels>>,
}

impl Carry {
    pub(crate) fn lifted(&self) -> Option<&Carried> {
        self.held.as_ref().filter(|held| held.is_lifted)
    }

    pub(crate) fn is_lifted(&self, row: u64) -> bool {
        self.lifted().is_some_and(|held| held.row == row)
    }

    pub(crate) fn holds(&self, row: u64) -> bool {
        self.held.as_ref().is_some_and(|held| held.row == row)
    }

    /// The place the carried card is over, of so many beside each other in so many lines.
    fn over(&self, (across, down): (usize, usize)) -> Option<usize> {
        let at = self.lifted()?.pointer;
        self.seen.filter(|seen| seen.contains(&at))?;
        let field = self.field.filter(|field| field.contains(&at))?;
        let part = |into: Pixels, of: Pixels, count: usize| {
            let part = (into / of * count as f32) as usize;
            count.checked_sub(1).map(|last| part.min(last))
        };
        let into = at - field.origin;
        let column = part(into.x, field.size.width, across)?;
        Some(part(into.y, field.size.height, down)? * across + column)
    }
}

impl Tables {
    /// How many places there are beside each other, and in how many lines.
    fn places(&self) -> (usize, usize) {
        match self.open.asks.now.drawn {
            Drawing::Rows | Drawing::Screen(_) => (0, 0),
            Drawing::Board => (self.open.stacks.len(), 1),
            Drawing::Calendar(_) => (A_WEEK, Month::of(self.day_shown()).weeks),
        }
    }

    /// What is written as a row is put down at a place: a day keeps the time the cell had.
    fn put_down(&self, row: u64, place: usize) -> Option<(u32, String)> {
        match self.open.asks.now.drawn {
            Drawing::Rows | Drawing::Screen(_) => None,
            Drawing::Board => {
                let (column, _) = self.open.asks.now.grouped_by()?;
                Some((column, self.open.stacks.get(place)?.to.clone()?))
            }
            Drawing::Calendar(by) => {
                let day = Month::of(self.day_shown()).days().nth(place)?;
                let at = match self.open.cell(row, by) {
                    Cell::Day(was) => was.at,
                    _ => None,
                };
                Some((by, Day { day, at }.to_string()))
            }
        }
    }

    /// Whether the cards that are drawn can be carried: whoever reads this writes here, and what says
    /// where one stands can be written.
    pub(crate) fn carries_cards(&self) -> bool {
        let now = &self.open.asks.now;
        let by = now.headed_by();
        let column = by.and_then(|(by, every)| Some((self.open.column(by)?, every)));
        let takes = column.is_some_and(|(column, every)| match now.drawn {
            Drawing::Rows | Drawing::Screen(_) => false,
            Drawing::Board => takes_cards(column, every),
            Drawing::Calendar(_) => matches!(column.kind, Kind::Date { .. }),
        });
        takes & self.may_write()
    }

    /// The place a card would be put down at if it were let go now.
    pub(crate) fn lands_at(&self) -> Option<usize> {
        let held = self.open.carry.lifted()?;
        let place = self.open.carry.over(self.places())?;
        let is_another = place != held.from;
        let takes = is_another & self.put_down(held.row, place).is_some();
        takes.then_some(place)
    }

    pub(crate) fn takes_hold(
        &mut self,
        row: u64,
        from: usize,
        pressed: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.open.carry.held = Some(Carried {
            row,
            from,
            pressed,
            pointer: pressed,
            drawn: None,
            is_lifted: false,
        });
        cx.notify();
    }

    pub(crate) fn carries_on(&mut self, moved: &MouseMoveEvent, cx: &mut Context<Self>) {
        let is_pressed = moved.pressed_button == Some(MouseButton::Left);
        let Some(held) = &mut self.open.carry.held else {
            return;
        };
        if !is_pressed {
            self.open.carry.held = None;
            return cx.notify();
        }
        let by = moved.position - held.pressed;
        let strays = f32::from(by.x).hypot(f32::from(by.y)) > A_PRESS_STRAYS;
        held.is_lifted |= strays;
        held.pointer = moved.position;
        if held.is_lifted {
            cx.notify();
        }
    }

    pub(crate) fn lets_go(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(held) = &mut self.open.carry.held {
            held.pointer = at;
        }
        let place = self.lands_at();
        let Some(held) = self.open.carry.held.take() else {
            return;
        };
        if let Some((column, to)) = place.and_then(|place| self.put_down(held.row, place)) {
            self.write(held.row, column, to, cx);
            self.open.lights_card(held.row);
        }
        cx.notify();
    }
}
