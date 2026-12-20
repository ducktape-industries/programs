//! A table's column widths: those its page keeps, as kept, else an equal share of the room the
//! kept ones leave, never narrower than a drag goes; and a drag.
pub(crate) const KEPT_WIDTH_UNITS_PER_REM: f32 = 100.;

pub(crate) fn widths(count: usize, kept: &[u32], room: f32, narrowest: f32) -> Vec<f32> {
    let held: Vec<Option<f32>> = (0..count)
        .map(|column| Some(*kept.get(column)? as f32 / KEPT_WIDTH_UNITS_PER_REM))
        .collect();
    let taken: f32 = held.iter().flatten().sum();
    let open = held.iter().filter(|held| held.is_none()).count();
    let share = ((room - taken) / open as f32).max(narrowest);
    (held.into_iter())
        .map(|held| held.unwrap_or(share))
        .collect()
}

/// Where a table slid sideways `slid` rems lands moved `by`: never before its start nor past
/// `most`, how far its columns reach past the page.
pub(crate) fn slid(slid: f32, by: f32, most: f32) -> f32 {
    (slid + by).clamp(0., most)
}

impl crate::Pages {
    pub(crate) fn slide_table(&mut self, table: u64, by: f32, most: f32, cx: crate::Cx) {
        let was = self.table_x.get(&table).copied().unwrap_or_default();
        let now = slid(was, by, most);
        let moved = (now - was).abs() > 0.;
        if moved {
            self.table_x.insert(table, now);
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
