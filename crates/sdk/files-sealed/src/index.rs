//! A sealed folder's search index: each entry's names and, for a text file, its text,
//! kept sealed under the member's state key in its device's store, brought up from the folders whose
//! last change moved and in them the files whose content did, on a person's device or the node.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;
use files_contract::{BlobId, NodeRow, ask};
use mls_view::mls_keys::Keys;

use crate::{FilesHost, Held, Named, Opened, SEGMENT, fault, inside};

#[derive(Default, BorshSerialize, BorshDeserialize)]
pub struct Index {
    entries: BTreeMap<String, Indexed>,
    folders: BTreeMap<String, BlobId>,
}

struct Folder {
    names: Vec<String>,
    path: String,
    change: Option<BlobId>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Indexed {
    names: Vec<String>,
    dir: bool,
    file: Option<BlobId>,
    text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Hit {
    pub names: Vec<String>,
    pub dir: bool,
    pub text: bool,
    pub said: Option<String>,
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

pub async fn load<H: FilesHost>(host: &H, held: &Held<H>, folder: &str) -> Result<Index, Error> {
    let label = label(folder);
    let Some(kept) = host.kept(&label).await? else {
        return Ok(Index::default());
    };
    let opened = held.keys(host).open(label.clone(), kept).await?;
    Ok(opened
        .and_then(|plain| borsh::from_slice(&plain).ok())
        .unwrap_or_default())
}

pub async fn keep<H: FilesHost>(
    host: &H,
    held: &Held<H>,
    folder: &str,
    index: &Index,
) -> Result<(), Error> {
    let label = label(folder);
    let plain = borsh::to_vec(index).map_err(fault)?;
    let sealed = held.keys(host).seal(label.clone(), plain).await?;
    host.keep(&label, sealed).await
}

fn text_of(bytes: &[u8], whole: bool) -> bool {
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(cut) => !whole && cut.error_len().is_none(),
    }
}

async fn read_text<H: FilesHost>(
    host: &H,
    opened: &Opened<'_, H>,
    named: &Named,
) -> Result<Option<String>, Error> {
    let (first, whole) = opened.read(host, named, SEGMENT).await?;
    if !text_of(&first, whole) {
        return Ok(None);
    }
    let bytes = match whole {
        true => first,
        false => opened.read(host, named, u64::MAX).await?.0,
    };
    Ok(String::from_utf8(bytes).ok())
}

async fn with_changes<H: FilesHost>(
    host: &H,
    folders: Vec<(Vec<String>, String)>,
) -> Result<Vec<Folder>, Error> {
    if folders.is_empty() {
        return Ok(Vec::new());
    }
    let paths = folders.iter().map(|(_, path)| path.clone()).collect();
    let changes = host.query(ask::LastChanges { paths }).await?;
    let with_change = |((names, path), change)| Folder {
        names,
        path,
        change,
    };
    Ok(folders.into_iter().zip(changes).map(with_change).collect())
}

impl Index {
    pub async fn bring_up<H: FilesHost>(
        &mut self,
        host: &H,
        opened: &Opened<'_, H>,
    ) -> Result<bool, Error> {
        let top = vec![(Vec::new(), opened.folder.clone())];
        let mut waiting = with_changes(host, top).await?;
        let mut read = Vec::new();
        while let Some(folder) = waiting.pop() {
            let known = self.folders.get(&folder.path);
            let stands = known.is_some() & (known == folder.change.as_ref());
            if stands {
                continue;
            }
            let inner = self.read_folder(host, opened, &folder).await?;
            waiting.extend(with_changes(host, inner).await?);
            read.push((folder.path, folder.change));
        }
        let changed = !read.is_empty();
        for (path, change) in read {
            match change {
                Some(change) => self.folders.insert(path, change),
                None => self.folders.remove(&path),
            };
        }
        Ok(changed)
    }

    async fn read_folder<H: FilesHost>(
        &mut self,
        host: &H,
        opened: &Opened<'_, H>,
        folder: &Folder,
    ) -> Result<Vec<(Vec<String>, String)>, Error> {
        let directly = |path: &&String| {
            let above = path.rsplit_once('/').map(|(above, _)| above);
            above == Some(folder.path.as_str())
        };
        let mut gone: BTreeSet<String> = self.entries.keys().filter(directly).cloned().collect();
        let mut inner = Vec::new();
        for named in opened.list(host, &folder.names).await? {
            let mut names = folder.names.clone();
            names.push(named.name.clone());
            let (dir, file) = match &named.entry.node {
                NodeRow::Dir { .. } => (true, None),
                NodeRow::File { file, .. } => (false, Some(*file)),
                NodeRow::Symlink { .. } => continue,
            };
            let path = named.entry.path.clone();
            gone.remove(&path);
            let text = match self.entries.remove(&path) {
                Some(was) if was.file == file => was.text,
                _ if dir => None,
                _ => read_text(host, opened, &named).await?,
            };
            if dir {
                inner.push((names.clone(), path.clone()));
            }
            let indexed = Indexed {
                names,
                dir,
                file,
                text,
            };
            self.entries.insert(path, indexed);
        }
        for path in gone {
            self.entries.retain(|below, _| !inside(&path, below));
            self.folders.retain(|below, _| !inside(&path, below));
        }
        Ok(inner)
    }

    pub fn find(&self, asked: &str) -> Vec<Hit> {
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
            folders: BTreeMap::new(),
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
