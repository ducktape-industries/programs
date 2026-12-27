//! Light turned into a few kinds of print, clean at its edges: each cell gets one kind, specks go
//! with their neighbours, and what is deep keeps a bare rim so that a thing keeps its outline.
use crate::picture::Light;

pub(crate) const EMPTY: u8 = 0;
pub(crate) const FAINT: u8 = 1;
pub(crate) const MIDDLE: u8 = 2;
pub(crate) const DEEP: u8 = 3;
pub(crate) const BARE: u8 = 4;

const FROM_LIGHT: [(f32, u8); 3] = [(0.17, FAINT), (0.33, MIDDLE), (0.52, DEEP)];

const CALM: f32 = 0.35;
const CALM_REACH: usize = 2;
const SET_OFF: f32 = 0.7;
const SET_OFF_REACH: usize = 10;
const ALIKE_NEIGHBOURS: usize = 4;
const LEAST_CELLS_FOR_LETTERS: usize = 6;

pub(crate) struct Kinds {
    pub(crate) wide: usize,
    pub(crate) cells: Vec<u8>,
}

/// Sums over any rectangle of a grid, each in one step.
struct Sums {
    wide: usize,
    sums: Vec<f64>,
}

impl Sums {
    fn of(light: &Light, value: impl Fn(f64) -> f64) -> Self {
        let wide = light.wide + 1;
        let mut sums = vec![0.; wide * (light.high + 1)];
        for (row, points) in light.points.chunks_exact(light.wide).enumerate() {
            let mut run = 0.;
            for (column, point) in points.iter().enumerate() {
                run += value(f64::from(*point));
                sums[(row + 1) * wide + column + 1] = sums[row * wide + column + 1] + run;
            }
        }
        Self { wide, sums }
    }

    fn mean(&self, columns: [usize; 2], rows: [usize; 2]) -> f32 {
        let at = |row: usize, column: usize| self.sums[row * self.wide + column];
        let sum = at(rows[1], columns[1]) - at(rows[0], columns[1]) - at(rows[1], columns[0])
            + at(rows[0], columns[0]);
        let cells = (columns[1] - columns[0]) * (rows[1] - rows[0]);
        (sum / cells as f64) as f32
    }
}

fn within(at: usize, reach: usize, end: usize) -> [usize; 2] {
    [at.saturating_sub(reach), (at + reach + 1).min(end)]
}

fn each(light: &Light, asked: impl Fn(f32, usize, usize) -> f32) -> Light {
    let points = (light.points.iter().enumerate())
        .map(|(i, point)| asked(*point, i % light.wide, i / light.wide));
    Light {
        points: points.collect(),
        ..*light
    }
}

fn with_grain_evened_out_where_nothing_happens(light: &Light) -> Light {
    let (sums, squares) = (Sums::of(light, |x| x), Sums::of(light, |x| x * x));
    let grain = 0.09 * CALM;
    each(light, |own, column, row| {
        let columns = within(column, CALM_REACH, light.wide);
        let rows = within(row, CALM_REACH, light.high);
        let mean = sums.mean(columns, rows);
        let rough = (squares.mean(columns, rows) - mean * mean).max(0.).sqrt();
        let x = ((rough - grain) / grain).clamp(0., 1.);
        mean + (own - mean) * x * x * (3. - 2. * x)
    })
}

fn set_off_from_what_is_around(light: &Light) -> Light {
    let sums = Sums::of(light, |x| x);
    each(light, |own, column, row| {
        let columns = within(column, SET_OFF_REACH, light.wide);
        let rows = within(row, SET_OFF_REACH, light.high);
        (own + SET_OFF * (own - sums.mean(columns, rows))).clamp(0., 1.)
    })
}

fn kind_of(light: f32) -> u8 {
    let reached = FROM_LIGHT.iter().rev().find(|(from, _)| light > *from);
    reached.map_or(EMPTY, |(_, kind)| *kind)
}

fn without_specks(kinds: &Kinds) -> Kinds {
    let (wide, from) = (kinds.wide, &kinds.cells);
    let high = from.len() / wide;
    let mut cells = from.clone();
    for row in 1..high.max(1) - 1 {
        for column in 1..wide.max(1) - 1 {
            let at = row * wide + column;
            let mut many = [0; BARE as usize];
            for above in [at - wide, at, at + wide] {
                for near in above - 1..=above + 1 {
                    many[usize::from(from[near])] += 1;
                }
            }
            if many[usize::from(from[at])] >= ALIKE_NEIGHBOURS {
                continue;
            }
            let most = (0..many.len()).rev().max_by_key(|kind| many[*kind]);
            cells[at] = most.map_or(from[at], |kind| kind as u8);
        }
    }
    Kinds { wide, cells }
}

fn keep_letters_off_the_ends_of_each_run(
    lettered: &mut [bool],
    start: usize,
    cells: usize,
    step: usize,
) {
    let mut from = 0;
    for end in 0..=cells {
        let goes_on = end < cells && lettered[start + end * step];
        if goes_on {
            continue;
        }
        let long = end - from;
        if long >= LEAST_CELLS_FOR_LETTERS {
            lettered[start + from * step] = false;
            lettered[start + (end - 1) * step] = false;
        } else {
            (from..end).for_each(|cell| lettered[start + cell * step] = false);
        }
        from = end + 1;
    }
}

fn rimmed(kinds: Kinds) -> Kinds {
    let Kinds { wide, mut cells } = kinds;
    let high = cells.len() / wide;
    let mut lettered: Vec<bool> = cells.iter().map(|kind| *kind == DEEP).collect();
    (0..high)
        .for_each(|row| keep_letters_off_the_ends_of_each_run(&mut lettered, row * wide, wide, 1));
    (0..wide).for_each(|column| {
        keep_letters_off_the_ends_of_each_run(&mut lettered, column, high, wide)
    });
    for (kind, lettered) in cells.iter_mut().zip(lettered) {
        let is_rim = *kind == DEEP && !lettered;
        if is_rim {
            *kind = BARE;
        }
    }
    Kinds { wide, cells }
}

pub(crate) fn kinds(light: &Light, exposure: f32) -> Kinds {
    let set_off = set_off_from_what_is_around(&with_grain_evened_out_where_nothing_happens(light));
    let cells = set_off.points.iter().map(|point| kind_of(point * exposure));
    let told = Kinds {
        wide: light.wide,
        cells: cells.collect(),
    };
    rimmed(without_specks(&without_specks(&told)))
}
