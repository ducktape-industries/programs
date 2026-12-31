//! Paths as files spells them (NFC, absolute, `/`-separated), and the namespace roots a network
//! names in files' params: each a top folder and the folders `depth` levels beneath it, which the
//! chain alone writes: one folder per account (`homes.rs`), or one program's, by its id now.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx, Range};

#[cfg(test)]
mod tests;
pub use files_contract::paths::*;

/// The nearest marked path at or above each one asked for, with each folder looked up once however
/// many of the paths lie in it.
#[derive(Default)]
pub(crate) struct Nearest(BTreeMap<String, Option<String>>);

impl Nearest {
    pub(crate) fn at_or_above(
        &mut self,
        segments: &[String],
        is_marked: impl Fn(&String) -> Result<bool, Error>,
    ) -> Result<Option<String>, Error> {
        let mut passed = Vec::new();
        let mut nearest = None;
        for len in (1..=segments.len()).rev() {
            let path = join(&segments[..len]);
            if let Some(known) = self.0.get(&path) {
                nearest = known.clone();
                break;
            }
            let ends_here = is_marked(&path)?;
            passed.push(path.clone());
            if ends_here {
                nearest = Some(path);
                break;
            }
        }
        let passed = passed.into_iter().map(|path| (path, nearest.clone()));
        self.0.extend(passed);
        Ok(nearest)
    }
}

/// Which of `paths` have a row below them in a table kept by path. One read answers every path up to
/// the row it met, so what it costs goes by the rows that lie between the paths and not by the paths.
pub(crate) fn with_rows_below<'a>(
    ctx: &QueryCtx,
    table: &str,
    paths: impl Iterator<Item = &'a str>,
) -> BTreeSet<String> {
    let below = |path: &'a str| ([table, path, "/"].concat().into_bytes(), path);
    let below: BTreeMap<Vec<u8>, &str> = paths.map(below).collect();
    let end = abi::prefix_end(table.as_bytes());
    let mut found = BTreeSet::new();
    let mut met: Option<Vec<u8>> = None;
    for (start, path) in below {
        let is_past_it = met.as_ref().is_none_or(|row| *row < start);
        if is_past_it {
            let next = Range::new(start.clone(), end.clone()).limit(1);
            let Some(row) = ctx.scan(next).pop() else {
                break;
            };
            met = Some(row.key);
        }
        let holds_it = met.as_ref().is_some_and(|row| row.starts_with(&start));
        if holds_it {
            found.insert(path.to_owned());
        }
    }
    found
}
