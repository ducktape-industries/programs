//! How far the rows are scrolled to the side. The app brings a line into sight by itself, and never a
//! column, so whoever goes on to a cell by keys is taken there from here.
use std::ops::Range;

use view::Point;
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Across {
    pub(crate) scroll: ScrollHandle,
    /// The left edge of what is seen, and how wide that is.
    seen: Option<(Pixels, Pixels)>,
    /// The left edge of the rows, which is out of sight once they are scrolled, and how wide they are.
    rows: Option<(Pixels, Pixels)>,
    /// The space the fixed count takes from the left edge at the foot.
    count: Option<Pixels>,
    /// A column that was added here, shown once the rows are as wide as it makes them.
    pub(crate) comes: Option<u32>,
}

impl Across {
    pub(crate) fn is_seen_in(&mut self, pane: &Bounds<Pixels>) {
        self.seen = Some((pane.origin.x, pane.size.width));
    }

    pub(crate) fn rows_lie_in(&mut self, rows: &Bounds<Pixels>) {
        self.rows = Some((rows.origin.x, rows.size.width));
    }

    pub(crate) fn count_lies_in(&mut self, count: &Bounds<Pixels>) {
        self.count = Some(count.size.width);
    }

    /// Which part of the rows is in sight. At the foot the count stays over the scrolled columns.
    pub(crate) fn room(&self, at_foot: bool) -> Option<Range<Pixels>> {
        let (edge, wide) = self.seen?;
        let (begins, _) = self.rows?;
        let past = edge - begins;
        let left = match at_foot {
            true => past + self.count?,
            false => past,
        };
        Some(left..past + wide)
    }

    pub(crate) fn reaches(&self, right: Pixels) -> bool {
        self.rows.is_some_and(|(_, wide)| right <= wide)
    }

    /// Scrolls by the least that shows what stands from `left` to `right` of the rows, and its beginning
    /// where there is no room for all of it.
    pub(crate) fn shows(&mut self, left: Pixels, right: Pixels) {
        let (Some((edge, wide)), Some((begins, all))) = (self.seen, self.rows) else {
            return;
        };
        let past = edge - begins;
        let to = match left < past {
            true => left,
            false => past.max(left.min(right - wide)),
        };
        if to != past {
            self.scroll.set_offset(Point { x: -to, y: px(0.) });
            self.rows = Some((edge - to, all));
        }
    }
}
