//! Where a board's objects lie, so that what stands in a part of it is found without the rest: each is
//! kept at its upper left corner, in cells at least as wide and as high as it is.
use sketch_contract::Area;
use std::collections::BTreeSet;

/// How wide it is as a power of two, then its column and its row among cells like it.
type Cell = (u32, i64, i64);

fn cell(area: Area) -> Cell {
    let longer = area.width.max(area.height);
    let wide = u32::BITS - longer.leading_zeros();
    let origin = area.origin;
    (
        wide,
        i64::from(origin.x) >> wide,
        i64::from(origin.y) >> wide,
    )
}

#[derive(Default)]
pub struct Grid(BTreeSet<(Cell, u64)>);

impl Grid {
    pub fn put(&mut self, id: u64, area: Area) {
        self.0.insert((cell(area), id));
    }
    pub fn take(&mut self, id: u64, area: Area) {
        self.0.remove(&(cell(area), id));
    }
    pub fn whatever_may_touch(&self, area: Area) -> Vec<u64> {
        let (lo, hi) = (area.origin, area.corner());
        let mut found = Vec::new();
        let mut from: Cell = (0, i64::MIN, i64::MIN);
        while let Some(&((wide, column, row), _)) = self.0.range((from, 0)..).next() {
            let (left, right) = ((i64::from(lo.x) >> wide) - 1, i64::from(hi.x) >> wide);
            let (top, bottom) = ((i64::from(lo.y) >> wide) - 1, i64::from(hi.y) >> wide);
            from = if column < left {
                (wide, left, top)
            } else if column > right {
                (wide + 1, i64::MIN, i64::MIN)
            } else if row < top {
                (wide, column, top)
            } else {
                let down = ((wide, column, row), 0)..=((wide, column, bottom), u64::MAX);
                if row <= bottom {
                    found.extend(self.0.range(down).map(|(_, id)| *id));
                }
                (wide, column + 1, top)
            };
        }
        found
    }
}
