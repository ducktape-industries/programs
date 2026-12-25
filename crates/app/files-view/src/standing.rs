//! What stands where a form writes. A form that makes or moves something reads it at every press and
//! writes over nothing; one that deletes or replaces goes over what the person saw, and where files
//! say that moved, says who changed it and goes on from what stands now.
use std::collections::BTreeMap;

use files_contract::{BlobId, Change, Content, EntryRow, NodeRow, PageRequest};
use view::Ended;
use view::prelude::*;

use crate::sealed::{Named, Writing};
use crate::sealing::split;
use crate::state::parent_of;
use crate::upload::Upload;
use crate::words;
use crate::write::{Form, Write, Wrote};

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

/// Under which names what stands is read: as files hold them, or by the clear names of the sealed
/// `folder`.
pub(crate) enum Names<'n, 'w> {
    Open,
    Sealed {
        folder: &'n str,
        writing: &'n Writing<'w>,
    },
}

impl Names<'_, '_> {
    async fn all(&self, host: &Host, paths: &[String]) -> Result<Vec<Option<EntryRow>>, Error> {
        let Names::Sealed { folder, writing } = self else {
            let paths = paths.to_vec();
            return host.query(files_contract::ask::Entries { paths }).await;
        };
        let mut listed: BTreeMap<Vec<String>, Vec<Named>> = BTreeMap::new();
        let mut found = Vec::new();
        for path in paths {
            let (below, name) =
                split(folder, path).ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
            if !listed.contains_key(&below) {
                let stored = vec![writing.path(&below)?];
                let there = host.query(files_contract::ask::Entries { paths: stored });
                let named = match there.await?.into_iter().flatten().next() {
                    Some(_) => writing.list(host, &below).await?,
                    None => Vec::new(),
                };
                listed.insert(below.clone(), named);
            }
            let named = listed[&below].iter().find(|named| named.name == name);
            found.push(named.map(|named| named.entry.clone()));
        }
        Ok(found)
    }

    async fn at(&self, host: &Host, path: &str) -> Result<Option<EntryRow>, Error> {
        let found = self.all(host, &[path.to_owned()]).await?;
        Ok(found.into_iter().flatten().next())
    }

    async fn holds_folder(&self, host: &Host, path: &str) -> Result<bool, Error> {
        match self {
            Names::Open => lists(host, path).await,
            Names::Sealed { folder, .. } if *folder == path => Ok(true),
            Names::Sealed { .. } => {
                let entry = self.at(host, path).await?;
                Ok(entry.is_some_and(|entry| matches!(entry.node, NodeRow::Dir { .. })))
            }
        }
    }

    fn out_of_reach(&self, changes: &[Change]) -> Option<Held> {
        let Names::Sealed { folder, .. } = self else {
            return None;
        };
        let is_below = |path: &str| split(folder, path).is_some();
        changes.iter().find_map(|change| match change {
            Change::Move { from, to } if is_below(from) & !is_below(to) => {
                Some(Held::Name(words::SEALED_STAYS.into()))
            }
            Change::Move { from: path, .. }
            | Change::Put { path, .. }
            | Change::Mkdir { path }
            | Change::Remove { path }
                if !is_below(path) =>
            {
                Some(Held::Place(words::SEALED_ITSELF.into()))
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
    let is_stale = matches!(&ended, Ended::Refused(refusal) if refusal.code == "stale");
    if !is_stale | matches!(write, Write::Edit { .. }) {
        return Went::Ended(ended);
    }
    let held = moved(host, names, write, changes).await;
    Went::Held(held.unwrap_or(Held::Moved(words::MOVED_AS_SENT)))
}

fn makes_or_moves(write: &Write) -> bool {
    matches!(
        write,
        Write::NewFolder { .. } | Write::NewFile { .. } | Write::Rename { .. }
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
        if let Some(held) = in_the_way(host, names, change).await? {
            return Ok(Err(held));
        }
    }
    Ok(Ok(head))
}

async fn in_the_way(
    host: &Host,
    names: &Names<'_, '_>,
    change: &Change,
) -> Result<Option<Held>, Error> {
    let (to, needs_its_folder) = match change {
        Change::Move { from, to } => {
            if names.at(host, from).await?.is_none() {
                return Ok(Some(Held::Place(words::not_there(from))));
            }
            (to, matches!(names, Names::Sealed { .. }))
        }
        Change::Put { path, .. } | Change::Mkdir { path } => (path, true),
        _ => return Ok(None),
    };
    let folder = parent_of(to);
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
                return Ok(Held::Moved(words::MOVED_AS_SENT));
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
                if let Some(held) = in_the_way(host, names, change).await? {
                    return Ok(held);
                }
            }
            Ok(Held::Moved(words::MOVED_AS_SENT))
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
            Held::Moved(why) => self.waits_for_a_press(why, words::PRESS_AGAIN, cx),
            Held::Changed { said, base } => {
                self.base = base;
                self.waits_for_a_press(&said, words::PRESS_TO_DELETE, cx);
            }
            Held::Picked { standing, base } => {
                self.base = base;
                stand_beside(&mut self.upload, &mut self.contents, &standing);
                self.waits_for_a_press(words::PICKED_AMONG_OTHERS, words::PRESS_TO_UPLOAD, cx);
            }
        }
    }

    fn waits_for_a_press(&mut self, why: &str, then: &str, cx: &mut Context<Self>) {
        let said = match self.is_closed() {
            true => why.to_owned(),
            false => format!("{why} {then}"),
        };
        self.ends_unlanded(said, cx);
    }
}
