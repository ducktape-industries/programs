//! Which row goes where: the order and the headings of what was found, from the item the app sends.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use view::methods::{SpotlightFound, SpotlightRow};
use words::Fit;

const RECENT_SHOWN: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Heading {
    None,
    Recent,
    All,
    Found(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) heading: Heading,
    pub(crate) rows: Vec<u64>,
}

/// A row found by its own name, and where.
struct Named<'a> {
    in_front: bool,
    is_the_apps_own: bool,
    row: &'a SpotlightRow,
}

pub(crate) fn groups(found: &SpotlightFound) -> Vec<Group> {
    let mut by_name: Vec<Named<'_>> = Vec::new();
    let mut titled: Vec<Group> = Vec::new();
    let last = found.sources.len().saturating_sub(1);
    for (nth, source) in found.sources.iter().enumerate() {
        for section in &source.sections {
            if section.title.is_empty() {
                by_name.extend(section.rows.iter().map(|row| Named {
                    in_front: source.in_front,
                    is_the_apps_own: nth == last,
                    row,
                }));
                continue;
            }
            let heading = Heading::Found(section.title.clone());
            let rows = section.rows.iter().map(|row| row.row);
            match titled.iter_mut().find(|group| group.heading == heading) {
                Some(group) => group.rows.extend(rows),
                None => titled.push(Group {
                    heading,
                    rows: rows.collect(),
                }),
            }
        }
    }
    let mut groups = match found.text.is_empty() {
        true => recent_first(&by_name),
        false => vec![Group {
            heading: Heading::None,
            rows: best_first(&found.text, &by_name),
        }],
    };
    groups.extend(titled);
    groups.retain(|group| !group.rows.is_empty());
    groups
}

fn recent_first(listed: &[Named<'_>]) -> Vec<Group> {
    let mut recent: Vec<(u32, u64)> = (listed.iter())
        .filter_map(|named| Some((named.row.last_used?, named.row.row)))
        .collect();
    recent.sort_unstable();
    let recent: Vec<u64> = (recent.into_iter())
        .take(RECENT_SHOWN)
        .map(|(_, row)| row)
        .collect();
    let rest = (listed.iter())
        .map(|named| named.row.row)
        .filter(|row| !recent.contains(row))
        .collect();
    let rest = Group {
        heading: match recent.is_empty() {
            true => Heading::None,
            false => Heading::All,
        },
        rows: rest,
    };
    let recent = Group {
        heading: Heading::Recent,
        rows: recent,
    };
    vec![recent, rest]
}

/// Of rows alike in all else, the networks' and the app's own take turns, a network's first: the app
/// has few rows, and the many a network can hold would bury them.
fn best_first(typed: &str, listed: &[Named<'_>]) -> Vec<u64> {
    let folded = words::fold(typed);
    let mut turns = BTreeMap::new();
    let mut ranked: Vec<_> = (listed.iter())
        .map(|named| {
            let row = named.row;
            let fit = match named.is_the_apps_own {
                true => Fit::of_the_apps_own(&folded, &row.title, &row.meta),
                false => Fit::of(&folded, &row.title, &row.meta),
            };
            let fit = fit.max(Fit::of(&folded, &row.also, ""));
            let rank = (
                Reverse(row.app & named.in_front),
                Reverse(fit),
                Reverse(row.used),
                row.last_used.unwrap_or(u32::MAX),
            );
            let turn: &mut usize = turns.entry((named.is_the_apps_own, rank)).or_default();
            *turn += 1;
            ((rank, *turn), row.row)
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, row)| row).collect()
}
