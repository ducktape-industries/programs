//! Which row goes where: the order and the headings of what was found, from the item the app sends.
use std::cmp::Reverse;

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

pub(crate) fn groups(found: &SpotlightFound) -> Vec<Group> {
    let mut by_name: Vec<(bool, &SpotlightRow)> = Vec::new();
    let mut titled: Vec<Group> = Vec::new();
    for source in &found.sources {
        for section in &source.sections {
            if section.title.is_empty() {
                by_name.extend(section.rows.iter().map(|row| (source.in_front, row)));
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
            rows: best_first(&found.text, by_name),
        }],
    };
    groups.extend(titled);
    groups.retain(|group| !group.rows.is_empty());
    groups
}

fn recent_first(listed: &[(bool, &SpotlightRow)]) -> Vec<Group> {
    let mut recent: Vec<(u32, u64)> = (listed.iter())
        .filter_map(|(_, row)| Some((row.last_used?, row.row)))
        .collect();
    recent.sort_unstable();
    let recent: Vec<u64> = (recent.into_iter())
        .take(RECENT_SHOWN)
        .map(|(_, row)| row)
        .collect();
    let rest = (listed.iter())
        .map(|(_, row)| row.row)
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

fn best_first(typed: &str, listed: Vec<(bool, &SpotlightRow)>) -> Vec<u64> {
    let folded = words::fold(typed);
    let mut ranked: Vec<_> = (listed.into_iter())
        .map(|(in_front, row)| {
            let rank = (
                Reverse(row.app & in_front),
                Reverse(Fit::of(&folded, &row.title, &row.meta)),
                Reverse(row.used),
                row.last_used.unwrap_or(u32::MAX),
            );
            (rank, row.row)
        })
        .collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, row)| row).collect()
}
