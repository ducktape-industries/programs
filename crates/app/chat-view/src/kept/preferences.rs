//! Each folder and the choice for newly opened threads are independent personal fields.
//! The old closed-folder set is only an initial import, or the store of an older host.
use std::collections::BTreeSet;

use view::methods::{self, PersonalType};
use view::prelude::*;
use view::store::{self, Edits, Sharing, Store};

use super::{FOLDED, THREADS_BELOW};
use crate::Chat;
use crate::threads_open::ThreadsOpen;

const CLOSED: &str = "closed/";

fn closed(folder: u64) -> String {
    format!("{CLOSED}{folder}")
}

async fn folders(store: &Store, mode: Sharing) -> Result<BTreeSet<u64>, Error> {
    if mode == Sharing::Local {
        return Ok(store.get(FOLDED).await?.unwrap_or_default());
    }
    let kept = store.scan::<bool>(CLOSED).await?;
    Ok(kept
        .into_iter()
        .filter_map(|(key, closed)| {
            if !closed {
                return None;
            }
            key.strip_prefix(CLOSED)?.parse().ok()
        })
        .collect())
}

impl Chat {
    pub(crate) fn open_preferences(&mut self, cx: &mut Context<Self>) {
        self.preference_reads = None;
        let store = cx.store();
        let opening = store.personal(vec![
            store::children(CLOSED, PersonalType::Flag),
            store::field(THREADS_BELOW, PersonalType::Flag),
        ]);
        let revision = self.preferences.start();
        let reader = self.session.signer.clone();
        let open = async move {
            let mode = opening.await?;
            let old = if mode == Sharing::Personal {
                store.get::<BTreeSet<u64>>(FOLDED).await?
            } else {
                None
            };
            Ok::<_, Error>((mode, old))
        };
        cx.land(open, move |chat, opened, cx| {
            let same = chat.session.signer == reader && chat.preferences.current(revision);
            if !same {
                return;
            }
            let (mode, old) = match opened {
                Ok(opened) => opened,
                Err(error) => return cx.log_refused("opening personal chat settings", &error),
            };
            chat.preferences.opened(&cx.store(), mode);
            if let Some(old) = old {
                let import = old
                    .into_iter()
                    .map(|folder| (closed(folder), methods::encode(&true)))
                    .collect();
                let importing = cx.store().import(import);
                cx.land(importing, move |chat, imported, cx| {
                    if chat.session.signer != reader {
                        return;
                    }
                    match imported {
                        Ok(()) => chat.read_preferences(cx),
                        Err(error) => cx.log_refused("importing closed folders", &error),
                    }
                })
                .detach();
            } else {
                chat.read_preferences(cx);
            }
        })
        .detach();
    }

    fn read_preferences(&mut self, cx: &mut Context<Self>) {
        let mode = self.preferences.mode();
        if mode == Sharing::Opening {
            return;
        }
        let revision = self.preferences.changed();
        let store = cx.store();
        let read = async move {
            let closed = folders(&store, mode).await?;
            let below = store.get::<bool>(THREADS_BELOW).await?.unwrap_or_default();
            Ok::<_, Error>((closed, below))
        };
        cx.land(read, move |chat, result, cx| {
            if !chat.preferences.current(revision) {
                return;
            }
            match result {
                Ok((closed, below)) => {
                    chat.folded = closed;
                    chat.set_threads_below(below);
                    chat.preference_reads = Some(Default::default());
                    cx.notify();
                }
                Err(error) => cx.log_refused("reading chat settings", &error),
            }
        })
        .detach();
    }

    fn set_threads_below(&mut self, below: bool) {
        self.threads_open.open = match below {
            true => ThreadsOpen::BelowTheirMessage,
            false => ThreadsOpen::BesideTheRoom,
        };
    }

    pub(crate) fn preference_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.preferences.mode() != Sharing::Personal {
            if matches!(key, THREADS_BELOW | FOLDED) {
                self.read_preferences(cx);
            }
            return;
        }
        let folder = match key {
            THREADS_BELOW => None,
            _ => match key.strip_prefix(CLOSED).and_then(|id| id.parse().ok()) {
                Some(id) => Some(id),
                None => return,
            },
        };
        let Some(reads) = self.preference_reads.as_mut() else {
            return self.read_preferences(cx);
        };
        let name = key.to_owned();
        let read = cx.store().get::<bool>(key);
        let task = cx.land(read, move |chat, result, cx| {
            if let Some(reads) = &mut chat.preference_reads {
                reads.remove(&name);
            }
            let on = match result {
                Ok(value) => value.unwrap_or_default(),
                Err(error) => return cx.log_refused("reading a chat setting", &error),
            };
            match folder {
                None => chat.set_threads_below(on),
                Some(id) if on => {
                    chat.folded.insert(id);
                }
                Some(id) => {
                    chat.folded.remove(&id);
                }
            }
            cx.notify();
        });
        reads.insert(key.to_owned(), task);
    }

    fn edited_preference(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(reads) = &mut self.preference_reads {
            reads.remove(key);
        } else if self.preferences.mode() == Sharing::Personal {
            self.read_preferences(cx);
        }
    }

    pub(crate) fn save_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        let edit = Edits::from([(
            closed(folder),
            Some(methods::encode(&self.folded.contains(&folder))),
        )]);
        let legacy = Edits::from([(FOLDED.into(), Some(methods::encode(&self.folded)))]);
        self.preferences.save(&cx.store(), edit, legacy);
        self.edited_preference(&closed(folder), cx);
    }

    pub(crate) fn save_threads_open(&mut self, cx: &mut Context<Self>) {
        self.preferences
            .set(&cx.store(), THREADS_BELOW, &self.threads_open.below());
        self.edited_preference(THREADS_BELOW, cx);
    }
}
