//! A sealed folder's search index on this device (J-997 L2.4 B): each entry's names and, for a
//! text file, its text, kept sealed in the view's store under the member's state key, brought up
//! from the folder's listing so only files whose content moved are read again.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use files::{BlobId, Node};
use view::prelude::*;

use super::{Held, Named, SEGMENT, Writing, fault};

#[derive(Default, BorshSerialize, BorshDeserialize)]
pub(crate) struct Index {
    entries: BTreeMap<String, Indexed>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Indexed {
    names: Vec<String>,
    dir: bool,
    file: Option<BlobId>,
    text: Option<String>,
}

pub(crate) struct Hit {
    pub(crate) names: Vec<String>,
    pub(crate) dir: bool,
    pub(crate) text: bool,
    pub(crate) said: Option<String>,
}

const AROUND: usize = 40;

fn around(line: &str, asked: &str) -> String {
    let lower = line.to_lowercase();
    let at = match lower.len() == line.len() {
        true => lower.find(asked).unwrap_or(0),
        false => 0,
    };
    let mut start = at.saturating_sub(AROUND);
    while !line.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (at + asked.len() + AROUND).min(line.len());
    while !line.is_char_boundary(end) {
        end += 1;
    }
    let head = if start > 0 { "…" } else { "" };
    let tail = if end < line.len() { "…" } else { "" };
    format!("{head}{}{tail}", line[start..end].trim())
}

fn label(folder: &str) -> String {
    format!("files-index/{folder}")
}

pub(crate) async fn load(host: &Host, held: &Held, folder: &str) -> Result<Index, Error> {
    let label = label(folder);
    let Some(kept) = view::store::get::<Vec<u8>>(host, &label).await? else {
        return Ok(Index::default());
    };
    let opened = held.opened(&label, &kept);
    Ok(opened
        .and_then(|plain| borsh::from_slice(&plain).ok())
        .unwrap_or_default())
}

pub(crate) fn keep(host: &Host, held: &Held, folder: &str, index: &Index) -> Result<(), Error> {
    let label = label(folder);
    let plain = borsh::to_vec(index).map_err(fault)?;
    view::store::set(host, &label, Some(&held.sealed(&label, &plain)?));
    Ok(())
}

fn text_of(bytes: &[u8], whole: bool) -> bool {
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(cut) => !whole && cut.error_len().is_none(),
    }
}

async fn read_text(
    host: &Host,
    writing: &Writing<'_>,
    at: Option<BlobId>,
    named: &Named,
) -> Result<Option<String>, Error> {
    let (first, whole) = writing.read(host, at, named, SEGMENT).await?;
    if !text_of(&first, whole) {
        return Ok(None);
    }
    let bytes = match whole {
        true => first,
        false => writing.read(host, at, named, u64::MAX).await?.0,
    };
    Ok(String::from_utf8(bytes).ok())
}

impl Index {
    pub(crate) async fn bring_up(
        &mut self,
        host: &Host,
        writing: &Writing<'_>,
    ) -> Result<bool, Error> {
        let mut kept = std::mem::take(&mut self.entries);
        let mut changed = false;
        let mut dirs = vec![Vec::<String>::new()];
        while let Some(below) = dirs.pop() {
            let (at, listed) = writing.list(host, &below).await?;
            for named in listed {
                let mut names = below.clone();
                names.push(named.name.clone());
                let (dir, file) = match &named.entry.node {
                    Node::Dir { .. } => (true, None),
                    Node::File { file, .. } => (false, Some(*file)),
                    Node::Symlink { .. } => continue,
                };
                let was = kept.remove(&named.entry.path);
                let text = match was {
                    Some(was) if was.file == file => was.text,
                    _ => {
                        changed = true;
                        match dir {
                            true => None,
                            false => read_text(host, writing, at, &named).await?,
                        }
                    }
                };
                if dir {
                    dirs.push(names.clone());
                }
                let indexed = Indexed {
                    names,
                    dir,
                    file,
                    text,
                };
                self.entries.insert(named.entry.path, indexed);
            }
        }
        Ok(changed || !kept.is_empty())
    }

    pub(crate) fn find(&self, asked: &str) -> Vec<Hit> {
        let asked = asked.trim().to_lowercase();
        if asked.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<Hit> = (self.entries.values())
            .filter_map(|indexed| {
                let name = indexed.names.last()?.to_lowercase();
                let said = (indexed.text.as_deref())
                    .and_then(|text| {
                        text.lines()
                            .find(|line| line.to_lowercase().contains(&asked))
                    })
                    .map(|line| around(line, &asked));
                (name.contains(&asked) || said.is_some()).then(|| Hit {
                    names: indexed.names.clone(),
                    dir: indexed.dir,
                    text: indexed.text.is_some(),
                    said,
                })
            })
            .collect();
        hits.sort_by(|a, b| a.names.cmp(&b.names));
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn indexed(names: &[&str], text: &str) -> Indexed {
        Indexed {
            names: names.iter().map(|name| name.to_string()).collect(),
            dir: false,
            file: None,
            text: Some(text.to_owned()),
        }
    }

    #[test]
    fn a_hit_shows_the_stretch_of_its_line_around_the_match_not_the_whole_line() {
        let long = format!("{} budget {}", "a".repeat(500), "b".repeat(500));
        let short = "Q4: the budget";
        let index = Index {
            entries: BTreeMap::from([
                ("x".to_owned(), indexed(&["long.txt"], &long)),
                ("y".to_owned(), indexed(&["short.txt"], short)),
            ]),
        };
        let hits = index.find("BUDGET");
        assert_eq!(hits.len(), 2);
        let said = hits[0].said.clone().unwrap();
        assert!(said.starts_with('…') && said.ends_with('…'), "{said}");
        assert!(said.contains("budget"));
        assert!(said.len() <= 2 * AROUND + "budget".len() + 2 * '…'.len_utf8());
        assert_eq!(hits[1].said.as_deref(), Some(short));
    }
}
