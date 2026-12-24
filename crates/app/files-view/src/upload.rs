//! An upload: files picked on the device (`file.pick`), each put as `chunk`
//! blobs the host reads from it (`op.put`), then one commit into a folder by
//! their names. A file no path takes is left out and says why on its row.
use files_contract::{Change, Content, EntryRow, NodeRow};
use view::methods::{BlobBody, FilePick, FileRelease, NewBlob, Pick, Picked};
use view::prelude::*;

use crate::state::Note;
use crate::write::{Write, path_in};
use crate::{Files, words};

pub(crate) struct Upload {
    pub(crate) name: String,
    pub(crate) size: u64,
    file: u64,
    pub(crate) path: Result<String, String>,
    pub(crate) replaces: bool,
    pub(crate) refused: Option<String>,
}

impl Upload {
    pub(crate) fn source(&self) -> crate::sealed::Source {
        crate::sealed::Source::Picked {
            file: self.file,
            size: self.size,
        }
    }

    pub(crate) fn blobs(&self) -> Vec<NewBlob> {
        (0..self.size.div_ceil(files_contract::CHUNK_SIZE))
            .map(|index| {
                let offset = index * files_contract::CHUNK_SIZE;
                NewBlob {
                    kind: files_contract::CHUNK.into(),
                    body: BlobBody::Picked {
                        file: self.file,
                        offset,
                        len: files_contract::CHUNK_SIZE.min(self.size - offset),
                    },
                }
            })
            .collect()
    }
}

pub(crate) fn uploads(folder: &str, picked: Vec<Picked>, listed: &[EntryRow]) -> Vec<Upload> {
    let mut named: Vec<String> = Vec::new();
    picked
        .into_iter()
        .map(|picked| {
            let path = path_in(folder, &picked.name);
            let there = path
                .as_ref()
                .ok()
                .and_then(|path| listed.iter().find(|entry| entry.path == *path));
            let path = path.and_then(|path| match there.map(|entry| &entry.node) {
                Some(node @ (NodeRow::Dir { .. } | NodeRow::Symlink { .. })) => {
                    Err(words::held_by(node))
                }
                _ if named.contains(&path) => Err(words::PICKED_TWICE.into()),
                _ => Ok(path),
            });
            if let Ok(path) = &path {
                named.push(path.clone());
            }
            Upload {
                name: picked.name,
                size: picked.size,
                file: picked.file,
                replaces: path.is_ok() && there.is_some(),
                path,
                refused: None,
            }
        })
        .collect()
}

pub(crate) fn going(uploads: &[Upload]) -> impl Iterator<Item = (&Upload, &str)> {
    uploads
        .iter()
        .filter_map(|upload| Some((upload, upload.path.as_deref().ok()?)))
}

pub(crate) fn sent(uploads: &[Upload]) -> Vec<&str> {
    going(uploads)
        .map(|(upload, _)| upload.name.as_str())
        .collect()
}

pub(crate) fn handles(uploads: &[Upload]) -> Vec<u64> {
    uploads.iter().map(|upload| upload.file).collect()
}

pub(crate) fn puts(
    uploads: &[Upload],
    content: impl Fn(usize) -> Content,
) -> Result<Vec<Change>, String> {
    let puts: Vec<Change> = going(uploads)
        .enumerate()
        .map(|(index, (_, path))| Change::Put {
            path: path.to_owned(),
            exec: false,
            meta: Default::default(),
            content: content(index),
        })
        .collect();
    match puts.is_empty() {
        true => Err(words::NOTHING_TO_UPLOAD.into()),
        false => Ok(puts),
    }
}

pub(crate) fn release(handles: Vec<u64>, host: &Host) {
    if !handles.is_empty() {
        host.notify::<FileRelease>(handles);
    }
}

impl Files {
    pub(crate) fn pick(&mut self, folder: String, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        self.picking = true;
        let ask = cx.host().ask::<FilePick>(Pick { multiple: true });
        cx.land(ask, move |view, answer, cx| view.picked(folder, answer, cx))
            .detach();
    }

    fn picked(
        &mut self,
        folder: String,
        answer: Result<Vec<Picked>, Error>,
        cx: &mut Context<Self>,
    ) {
        self.picking = false;
        let picked = match answer {
            Ok(picked) => picked,
            Err(refusal) => {
                self.note = Some(Note::Refused(design::sentence(&refusal)));
                cx.notify();
                return;
            }
        };
        if picked.is_empty() {
            return;
        }
        let Some(listed) = self.folder_at(&folder) else {
            return self.give_back(picked, words::FOLDER_LEFT.into(), cx);
        };
        let base = listed.base;
        if !listed.goes_on {
            let uploads = uploads(&folder, picked, &listed.entries);
            return self.open_upload(Write::Upload { folder }, base, uploads, cx);
        }
        self.picking = true;
        let paths = picked
            .iter()
            .filter_map(|file| path_in(&folder, &file.name).ok());
        let paths = paths.collect();
        let ask = cx.host().query(files_contract::ask::Entries { paths });
        cx.land(ask, move |view, stand, cx| {
            view.picking = false;
            let why = match stand {
                Ok(_) if view.folder_at(&folder).is_none() => words::FOLDER_LEFT.to_owned(),
                Ok(stand) => {
                    let stand: Vec<EntryRow> = stand.into_iter().flatten().collect();
                    let uploads = uploads(&folder, picked, &stand);
                    return view.open_upload(Write::Upload { folder }, base, uploads, cx);
                }
                Err(refusal) => design::sentence(&refusal),
            };
            view.give_back(picked, why, cx);
        })
        .detach();
    }

    fn give_back(&mut self, picked: Vec<Picked>, why: String, cx: &mut Context<Self>) {
        release(
            picked.iter().map(|picked| picked.file).collect(),
            &cx.host(),
        );
        self.note = Some(Note::Refused(why));
        cx.notify();
    }
}
