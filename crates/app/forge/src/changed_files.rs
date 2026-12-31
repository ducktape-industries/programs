//! The files that differ between two trees, in the order of their paths, each found as it is asked for.
//! A folder is read once the walk comes to it, and one both trees hold alike never, so a page of the
//! files costs what it lists however many more there are.
use std::collections::BTreeMap;

use ::program::Error;
use gitcore::diff::{Change, ChangeKind};
use gitcore::{Mode, Oid, TreeEntry};

use crate::reads::Reading;

type Side = Option<(Mode, Oid)>;

/// A read that is refused is answered once and ends the walk.
pub struct ChangedFiles<'a> {
    r: Reading<'a>,
    from: Vec<u8>,
    // The next one last.
    to_come: Vec<Differs>,
}

// A folder's path has the slash that ends it, so what one folder holds stands in the order of the
// paths beneath it.
struct Differs {
    path: Vec<u8>,
    is_folder: bool,
    old: Side,
    new: Side,
}

impl<'a> ChangedFiles<'a> {
    /// Those whose paths are `from` or come after it. Of the folders before them only the ones that
    /// hold `from` are read.
    pub fn between(r: Reading<'a>, old: Option<Oid>, new: Oid, from: &[u8]) -> ChangedFiles<'a> {
        let root = Differs {
            path: Vec::new(),
            is_folder: true,
            old: old.map(|id| (Mode::Directory, id)),
            new: Some((Mode::Directory, new)),
        };
        ChangedFiles {
            r,
            from: from.to_vec(),
            to_come: (root.old != root.new).then_some(root).into_iter().collect(),
        }
    }

    fn open(&mut self, folder: &Differs) -> Result<(), Error> {
        let mut held: BTreeMap<Vec<u8>, (Side, Side)> = BTreeMap::new();
        for entry in self.entries(folder.old)? {
            held.entry(in_order(&entry)).or_default().0 = Some((entry.mode, entry.id));
        }
        for entry in self.entries(folder.new)? {
            held.entry(in_order(&entry)).or_default().1 = Some((entry.mode, entry.id));
        }
        let differ = held.into_iter().filter(|(_, (old, new))| old != new);
        let differ = differ.map(|(name, (old, new))| Differs {
            path: [&folder.path[..], &name].concat(),
            is_folder: name.ends_with(b"/"),
            old,
            new,
        });
        let from = &self.from;
        let to_come = differ.filter(|next| {
            let holds_from = next.is_folder && from.starts_with(&next.path);
            next.path >= *from || holds_from
        });
        self.to_come.extend(to_come.rev());
        Ok(())
    }

    fn entries(&self, folder: Side) -> Result<Vec<TreeEntry>, Error> {
        match folder {
            Some((_, id)) => Ok(self.r.tree(&id)?.entries),
            None => Ok(Vec::new()),
        }
    }
}

impl Iterator for ChangedFiles<'_> {
    type Item = Result<Change, Error>;

    fn next(&mut self) -> Option<Result<Change, Error>> {
        while let Some(next) = self.to_come.pop() {
            if !next.is_folder {
                let kind = kind(next.old, next.new)?;
                return Some(Ok(Change {
                    path: next.path,
                    kind,
                }));
            }
            if let Err(refused) = self.open(&next) {
                self.to_come.clear();
                return Some(Err(refused));
            }
        }
        None
    }
}

fn in_order(entry: &TreeEntry) -> Vec<u8> {
    let mut name = entry.name.clone();
    if entry.mode.is_directory() {
        name.push(b'/');
    }
    name
}

fn kind(old: Side, new: Side) -> Option<ChangeKind> {
    Some(match (old, new) {
        (None, None) => return None,
        (None, Some((mode, id))) => ChangeKind::Added { mode, id },
        (Some((mode, id)), None) => ChangeKind::Deleted { mode, id },
        (Some((old_mode, old)), Some((new_mode, new))) if old == new => ChangeKind::ModeChanged {
            old_mode,
            new_mode,
            id: old,
        },
        (Some((old_mode, old)), Some((new_mode, new))) => ChangeKind::Modified {
            old_mode,
            new_mode,
            old,
            new,
        },
    })
}

#[cfg(test)]
mod tests;
