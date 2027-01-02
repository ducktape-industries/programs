//! What stands where a form writes. A form that makes or moves something reads it at every press and
//! writes over nothing; one that deletes or replaces goes over what the person saw, and where files
//! say that moved, says who changed it and goes on from what stands now.
use files_contract::{BlobId, Change, Content, EntryRow, NodeRow, PageRequest};
use files_sealed::split;
use view::Ended;
use view::prelude::*;

use crate::sealed::{Protection, Writing};
use crate::state::{ROOT, parent_of};
use crate::upload::Upload;
use crate::words;
use crate::write::{Form, Naming, Write, Wrote};

/// How a press ended: as files say, or kept from landing by what stands where it writes.
pub(crate) enum Went {
    Ended(Ended),
    Held(Held),
}

/// What keeps a press from landing, and what the form's next one goes by.
pub(crate) enum Held {
    /// The name typed is taken.
    Name(String),
    /// Where it writes, or what it moves, went.
    Place(String),
    /// What stands there moved as it was sent, in which words: the next press writes.
    Moved(&'static str),
    /// What it deletes was changed: the next press deletes it as it stands at `base`.
    Changed { said: String, base: Option<BlobId> },
    /// What it deletes is gone already.
    Gone,
    /// What stands at the picked files' paths at `base`.
    Picked {
        standing: Vec<EntryRow>,
        base: Option<BlobId>,
    },
}

/// Under which names what stands is read: as files hold them for `reader`, or by the clear names of
/// the sealed `folder`.
pub(crate) enum Names<'n, 'w> {
    Open {
        reader: Option<u64>,
    },
    Sealed {
        folder: &'n str,
        writing: &'n Writing<'w>,
    },
}

/// Find lists the last part as it stands, before anything else with the same prefix.
async fn entry_itself(host: &Host, path: &str) -> Result<Option<EntryRow>, Error> {
    let asked = files_contract::ask::Find {
        prefix: path.to_owned(),
        at: None,
        page: PageRequest::first(1),
    };
    let (_, found) = host.query(asked).await?;
    let first = found.items.into_iter().next();
    Ok(first.filter(|entry| entry.path == path).map(EntryRow::from))
}

pub(crate) async fn in_the_open(
    host: &Host,
    paths: &[String],
) -> Result<Vec<Option<EntryRow>>, Error> {
    let entries = paths.iter().map(|path| entry_itself(host, path));
    futures::future::try_join_all(entries).await
}

impl Names<'_, '_> {
    async fn all(&self, host: &Host, paths: &[String]) -> Result<Vec<Option<EntryRow>>, Error> {
        let Names::Sealed { folder, writing } = self else {
            return in_the_open(host, paths).await;
        };
        let asked: Vec<_> = (paths.iter())
            .map(|path| split(folder, path))
            .collect::<Option<_>>()
            .ok_or_else(|| Error::new("invalid", say!(write_below_sealed_folder_not)))?;
        let found = writing.find(host, &asked).await?;
        Ok(found.into_iter().map(|named| Some(named?.entry)).collect())
    }

    async fn at(&self, host: &Host, path: &str) -> Result<Option<EntryRow>, Error> {
        let found = self.all(host, &[path.to_owned()]).await?;
        Ok(found.into_iter().flatten().next())
    }

    async fn holds_folder(&self, host: &Host, path: &str) -> Result<bool, Error> {
        match self {
            Names::Open { .. } => lists(host, path).await,
            Names::Sealed { folder, .. } if *folder == path => Ok(true),
            Names::Sealed { .. } => {
                let entry = self.at(host, path).await?;
                Ok(entry.is_some_and(|entry| matches!(entry.node, NodeRow::Dir { .. })))
            }
        }
    }

    /// What keeps a path typed in the open from leading into a sealed folder, found out before any of
    /// its names below the seal is asked for.
    async fn leads_below_a_seal(
        &self,
        host: &Host,
        write: &Write,
        to: &str,
    ) -> Result<Option<Held>, Error> {
        let is_typed = !matches!(write.naming(), None | Some(Naming::Name));
        let (Names::Open { reader }, true) = (self, is_typed) else {
            return Ok(None);
        };
        let over = Protection::at(host, *reader, to, ROOT).await?;
        let over = over.filter(|over| split(over.folder(), to).is_some());
        Ok(over.map(|over| Held::Name(words::takes_nothing(over.folder()))))
    }

    fn out_of_reach(&self, changes: &[Change]) -> Option<Held> {
        let Names::Sealed { folder, .. } = self else {
            return None;
        };
        let is_below = |path: &str| split(folder, path).is_some();
        changes.iter().find_map(|change| match change {
            Change::Move { from, to } if is_below(from) & !is_below(to) => {
                Some(Held::Name(say!(what_is_sealed_stays_in).into()))
            }
            Change::Move { from: path, .. }
            | Change::Put { path, .. }
            | Change::Mkdir { path }
            | Change::Remove { path }
                if !is_below(path) =>
            {
                Some(Held::Place(say!(write_below_sealed_folder_not).into()))
            }
            _ => None,
        })
    }
}

/// Whether files list a folder at `path`: a home nothing was written to yet has no entry, and
/// stands.
async fn lists(host: &Host, path: &str) -> Result<bool, Error> {
    let asked = files_contract::ask::Listing {
        path: path.to_owned(),
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    match host.query(asked).await {
        Ok(_) => Ok(true),
        Err(refusal) if matches!(refusal.code.as_str(), "not_found" | "invalid_input") => Ok(false),
        Err(refusal) => Err(refusal),
    }
}

/// One press of a form: sent on what stands now, unless that keeps it from landing, and read again
/// where files refuse it because what stands moved as it was sent.
pub(crate) async fn pressed(
    host: &Host,
    names: &Names<'_, '_>,
    write: &Write,
    changes: &[Change],
    base: Option<BlobId>,
    send: impl AsyncFnOnce(Option<BlobId>) -> Result<Ended, Error>,
) -> Went {
    if let Some(held) = names.out_of_reach(changes) {
        return Went::Held(held);
    }
    let base = match before(host, names, write, changes, base).await {
        Ok(Ok(base)) => base,
        Ok(Err(held)) => return Went::Held(held),
        Err(refusal) => return Went::Ended(Ended::Unsent(refusal)),
    };
    let ended = send(base).await.unwrap_or_else(Ended::Unsent);
    if !ended.is_stale() | matches!(write, Write::Edit { .. }) {
        return Went::Ended(ended);
    }
    let held = moved(host, names, write, changes).await;
    Went::Held(held.unwrap_or(Held::Moved(say!(something_here_changed_at_same))))
}

fn makes_or_moves(write: &Write) -> bool {
    matches!(
        write,
        Write::NewFolder { .. }
            | Write::NewFile { .. }
            | Write::Link { .. }
            | Write::Copy { .. }
            | Write::Rename { .. }
    )
}

async fn head(host: &Host) -> Result<Option<BlobId>, Error> {
    let head = host.query(files_contract::ask::Head).await?;
    Ok(head.map(|row| row.id))
}

async fn before(
    host: &Host,
    names: &Names<'_, '_>,
    write: &Write,
    changes: &[Change],
    base: Option<BlobId>,
) -> Result<Result<Option<BlobId>, Held>, Error> {
    if let Write::Remove { path, .. } = write {
        let stands = names.at(host, path).await?;
        return Ok(stands.map(|_| base).ok_or(Held::Gone));
    }
    if !makes_or_moves(write) {
        return Ok(Ok(base));
    }
    let head = head(host).await?;
    for change in changes {
        if let Some(held) = in_the_way(host, names, write, change).await? {
            return Ok(Err(held));
        }
    }
    Ok(Ok(head))
}

/// In the open files make the folders a typed path names.
async fn in_the_way(
    host: &Host,
    names: &Names<'_, '_>,
    write: &Write,
    change: &Change,
) -> Result<Option<Held>, Error> {
    let to = match change {
        Change::Move { from, to } => {
            if names.at(host, from).await?.is_none() {
                return Ok(Some(Held::Place(words::not_there(from))));
            }
            to
        }
        Change::Symlink { path, target } => {
            let reaches = crate::queries::open_entry(host, target.clone()).await?;
            if reaches.is_none_or(|entry| matches!(entry.node, NodeRow::Symlink { .. })) {
                return Ok(Some(Held::Place(words::not_there(target))));
            }
            path
        }
        Change::Put { path, .. } | Change::Mkdir { path } => path,
        _ => return Ok(None),
    };
    if let Some(held) = names.leads_below_a_seal(host, write, to).await? {
        return Ok(Some(held));
    }
    let folder = parent_of(to);
    let is_named_in_it = matches!(write.naming(), Some(Naming::Name));
    let needs_its_folder = is_named_in_it || matches!(names, Names::Sealed { .. });
    if needs_its_folder && !names.holds_folder(host, folder).await? {
        return Ok(Some(Held::Place(words::not_there(folder))));
    }
    let there = names.at(host, to).await?;
    Ok(there.map(|entry| Held::Name(words::held_by(&entry.node))))
}

async fn moved(
    host: &Host,
    names: &Names<'_, '_>,
    write: &Write,
    changes: &[Change],
) -> Result<Held, Error> {
    let base = head(host).await?;
    match write {
        Write::Remove { path, .. } => {
            let Some(entry) = names.at(host, path).await? else {
                return Ok(Held::Gone);
            };
            let asked = files_contract::ask::LastChange { path: entry.path };
            let Some(row) = host.query(asked).await? else {
                return Ok(Held::Moved(say!(something_here_changed_at_same)));
            };
            let known = view::accounts::named(host, row.author.account()).await?;
            let who = words::author(&row.author, &known);
            let said = words::changed_under(&who, path);
            Ok(Held::Changed { said, base })
        }
        Write::Upload { folder } => {
            if !names.holds_folder(host, folder).await? {
                return Ok(Held::Place(words::not_there(folder)));
            }
            let paths: Vec<String> = (changes.iter())
                .filter_map(|change| match change {
                    Change::Put { path, .. } => Some(path.clone()),
                    _ => None,
                })
                .collect();
            let found = names.all(host, &paths).await?;
            let standing = paths.into_iter().zip(found);
            let standing = standing.filter_map(|(path, entry)| Some(EntryRow { path, ..entry? }));
            Ok(Held::Picked {
                standing: standing.collect(),
                base,
            })
        }
        _ => {
            for change in changes {
                if let Some(held) = in_the_way(host, names, write, change).await? {
                    return Ok(held);
                }
            }
            Ok(Held::Moved(say!(something_here_changed_at_same)))
        }
    }
}

/// What each picked file does now that `standing` is there: one whose name a folder or a link took
/// goes with none of what was sent for it.
fn stand_beside(uploads: &mut [Upload], contents: &mut Vec<Content>, standing: &[EntryRow]) {
    let mut going = 0;
    for upload in uploads {
        let Ok(path) = &upload.path else {
            continue;
        };
        let there = standing.iter().find(|entry| entry.path == *path);
        match there.map(|entry| &entry.node) {
            Some(node @ (NodeRow::Dir { .. } | NodeRow::Symlink { .. })) => {
                upload.path = Err(words::held_by(node));
                upload.replaces = false;
                if going < contents.len() {
                    contents.remove(going);
                }
            }
            there => {
                upload.replaces = there.is_some();
                going += 1;
            }
        }
    }
}

impl Form {
    pub(crate) fn went(
        &mut self,
        message: String,
        changes: Vec<Change>,
        went: Went,
        cx: &mut Context<Self>,
    ) {
        match went {
            Went::Ended(ended) => self.landed(message, changes, &ended, cx),
            Went::Held(held) => self.held_back(held, cx),
        }
    }

    fn held_back(&mut self, held: Held, cx: &mut Context<Self>) {
        match held {
            Held::Gone => {
                self.sending = false;
                cx.emit(Wrote::GoneAlready(self.write.on().to_owned()));
                cx.notify();
            }
            Held::Name(why) if !self.is_closed() => {
                self.stop(why);
                cx.notify();
            }
            Held::Name(why) => {
                let said = words::name_taken(&self.name.text(), &why);
                self.ends_unlanded(said, cx);
            }
            Held::Place(why) => self.ends_unlanded(why, cx),
            Held::Moved(why) => self.waits_for_a_press(why, say!(press_once_more), cx),
            Held::Changed { said, base } => {
                self.base = base;
                self.waits_for_a_press(&said, say!(press_once_more_to_delete), cx);
            }
            Held::Picked { standing, base } => {
                self.base = base;
                stand_beside(&mut self.upload, &mut self.contents, &standing);
                self.waits_for_a_press(
                    say!(this_folder_changed_after_you),
                    say!(list_says_what_each_file),
                    cx,
                );
            }
        }
    }

    fn waits_for_a_press(&mut self, why: &str, then: &str, cx: &mut Context<Self>) {
        let is_gone = self.is_closed() & !self.write.takes_text();
        let said = match is_gone {
            true => why.to_owned(),
            false => format!("{why} {then}"),
        };
        self.ends_unlanded(said, cx);
    }
}
