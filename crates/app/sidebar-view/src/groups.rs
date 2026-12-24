//! Desk's groups by hand: what naming a group, taking it apart, carrying it whole and putting a row
//! in it or out of it do to the rows that name it. A group is those rows and nothing more, so each
//! of these answers the rows it changes and leaves Desk in the order the person sees.
#[cfg(test)]
mod tests;

use std::cmp::Ordering;

use view::design::Lands;

use crate::model::{OpenItem, Rows, Writes};
use crate::resources;

/// What moves as one under the stars: a group with the rows it gathers, or a loose row.
struct Unit<'a> {
    group: Option<&'a str>,
    rows: Vec<&'a String>,
}

impl<'a> Unit<'a> {
    fn of(group: Option<&'a str>, row: &'a String) -> Self {
        Self {
            group,
            rows: vec![row],
        }
    }

    fn holds(&self, key: &str) -> bool {
        self.rows.iter().any(|row| row.as_str() == key)
    }
}

fn gathered<'a>(units: impl IntoIterator<Item = Unit<'a>>) -> Vec<Unit<'a>> {
    let mut gathered: Vec<Unit<'a>> = Vec::new();
    for unit in units {
        let named_before = (gathered.iter_mut())
            .find(|before| before.group.is_some() & (before.group == unit.group));
        match named_before {
            Some(before) => before.rows.extend(unit.rows),
            None => gathered.push(unit),
        }
    }
    gathered
}

/// Which way a group goes past what stands next to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Up,
    Down,
}

/// A group's name as a person or an agent may give it: one line that says something.
pub(crate) fn group_name(written: &str) -> Option<&str> {
    let name = written.trim();
    let one_line = !name.is_empty() & !name.contains(['\n', '\r']);
    one_line.then_some(name)
}

impl Rows {
    fn units(&self) -> Vec<Unit<'_>> {
        let loose = self.section(false).into_iter();
        gathered(loose.map(|(key, row)| Unit::of(row.shown_group(), key)))
    }

    fn laid_out(&self, units: &[Unit<'_>]) -> Writes {
        let places = (self.section(false).iter())
            .map(|(_, row)| row.place)
            .collect();
        let order = units.iter().flat_map(|unit| {
            let group = unit.group.map(str::to_owned);
            unit.rows.iter().map(move |key| (*key, group.clone()))
        });
        self.laid(order, places)
    }

    pub(crate) fn groups(&self) -> Vec<String> {
        (self.units().iter())
            .filter_map(|unit| unit.group.map(str::to_owned))
            .collect()
    }

    pub(crate) fn unit_of_group(&self, group: &str) -> Option<usize> {
        let units = self.units();
        units.iter().position(|unit| unit.group == Some(group))
    }

    pub(crate) fn unit_of_row(&self, key: &str) -> Option<usize> {
        self.units().iter().position(|unit| unit.holds(key))
    }

    pub(crate) fn unit_of_line(&self, id: &str) -> Option<usize> {
        match resources::desk_group(id) {
            Some(group) => self.unit_of_group(group),
            None => self.unit_of_row(id),
        }
    }

    pub(crate) fn unit_beside(&self, group: &str, way: Way) -> Option<usize> {
        let at = self.unit_of_group(group)?;
        match way {
            Way::Up => at.checked_sub(1),
            Way::Down => Some(at + 1).filter(|next| *next < self.units().len()),
        }
    }

    pub(crate) fn regrouped(&self, group: &str, name: Option<&str>) -> Writes {
        let changes = (name != Some(group)) & self.unit_of_group(group).is_some();
        if !changes {
            return Writes::default();
        }
        let renamed = self.units().into_iter().map(|unit| Unit {
            group: match unit.group == Some(group) {
                true => name,
                false => unit.group,
            },
            ..unit
        });
        let mut writes = self.laid_out(&gathered(renamed));
        let starred = (self.section(true).into_iter())
            .filter(|(_, row)| row.group.as_deref() == Some(group))
            .map(|(key, row)| {
                let renamed = OpenItem {
                    group: name.map(str::to_owned),
                    ..row.clone()
                };
                (key.clone(), renamed)
            });
        writes.open.extend(starred);
        let starts_folded = name
            .filter(|_| self.folded_groups.contains(group))
            .filter(|name| self.unit_of_group(name).is_none());
        writes
            .folds
            .extend(starts_folded.map(|name| (name.to_owned(), true)));
        writes
    }

    pub(crate) fn put_in(&self, key: &str, name: Option<&str>) -> Writes {
        let mut units = self.units();
        let held = units.iter().position(|unit| unit.holds(key));
        let (Some(at), Some((key, _))) = (held, self.open.get_key_value(key)) else {
            return Writes::default();
        };
        if units[at].group == name {
            return Writes::default();
        }
        units[at].rows.retain(|row| *row != key);
        let joined = (units.iter_mut()).find(|unit| name.is_some() & (unit.group == name));
        match joined {
            Some(unit) => unit.rows.push(key),
            None => units.insert(at + 1, Unit::of(name, key)),
        }
        self.laid_out(&units)
    }

    pub(crate) fn group_lands(&self, group: &str, over: &str) -> Option<(String, Lands)> {
        let (at, onto) = (self.unit_of_group(group)?, self.unit_of_line(over)?);
        let units = self.units();
        let unit = &units[onto];
        let head = unit.group.map(resources::desk_group_id);
        let folded = (unit.group).is_some_and(|group| self.folded_groups.contains(group));
        match onto.cmp(&at) {
            Ordering::Less => {
                let first = head.or_else(|| unit.rows.first().map(|key| (*key).clone()))?;
                Some((first, Lands::Above))
            }
            Ordering::Equal => None,
            Ordering::Greater => {
                let last = (head.filter(|_| folded))
                    .or_else(|| unit.rows.last().map(|key| (*key).clone()))?;
                Some((last, Lands::Below))
            }
        }
    }

    pub(crate) fn group_placed(&self, group: &str, onto: usize) -> Writes {
        let mut units = self.units();
        let held = units.iter().position(|unit| unit.group == Some(group));
        let Some(at) = held.filter(|_| onto < units.len()) else {
            return Writes::default();
        };
        let carried = units.remove(at);
        units.insert(onto, carried);
        self.laid_out(&units)
    }
}
