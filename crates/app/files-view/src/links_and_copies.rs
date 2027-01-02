//! A link to what stands at a path, and a copy of a file, each made under a path of its own: to what
//! they are offered, and where they go unless the person types another path. They are written as any
//! other write (`write.rs`), over nothing that stands (`standing.rs`).
use files_contract::{Content, NodeRow};
use view::prelude::*;

use crate::state::{child_of, name_of, parent_of};
use crate::write::{Form, Thing, Write};
use crate::{Files, queries, words};

impl Files {
    pub(crate) fn made_of(&self, path: &str) -> Vec<Write> {
        let is_open = self.reader.account.is_some() && self.seal_of(path).is_none();
        let stands = self.stands_at(path).filter(|_| is_open);
        let path = path.to_owned();
        match stands.map(|(thing, _)| thing) {
            Some(Thing::File { exec }) => {
                vec![
                    Write::Link { path: path.clone() },
                    Write::Copy { path, exec },
                ]
            }
            Some(Thing::Folder) => vec![Write::Link { path }],
            Some(Thing::Link) | None => Vec::new(),
        }
    }

    pub(crate) fn suggested_path(&self, write: &Write) -> String {
        let path = write.on();
        let beside = parent_of(path);
        let folder = match self.writes_beside(path) {
            true => beside.to_owned(),
            false => self.reader.home().unwrap_or_else(|_| beside.to_owned()),
        };
        let listed = self.folder_at(&folder);
        let stands = listed.map_or(&[][..], |folder| folder.entries.as_slice());
        let is_free = |to: &String| to != path && !stands.iter().any(|entry| entry.path == *to);
        let is_folder = matches!(self.stands_at(path), Some((Thing::Folder, _)));
        let (stem, extension) = match is_folder {
            true => (name_of(path), ""),
            false => split_name(name_of(path)),
        };
        let worded = words::beside(write, stem);
        let numbered = (2..).map(|number| format!("{worded} {number}{extension}"));
        [name_of(path).to_owned(), format!("{worded}{extension}")]
            .into_iter()
            .chain(numbered)
            .map(|name| child_of(&folder, &name))
            .find(is_free)
            .unwrap_or_default()
    }

    fn writes_beside(&self, path: &str) -> bool {
        let beside = parent_of(path);
        if self.folder_at(beside).is_some() {
            return !self.made_in(beside).is_empty();
        }
        let guard = self.stands_at(path).map(|(_, guard)| guard);
        guard.is_some_and(|guard| guard.at.as_deref() == Some(path) || self.reader.writes(&guard))
    }
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(dot) => name.split_at(dot),
    }
}

async fn held_at(host: Host, path: String) -> Result<Option<Content>, Error> {
    let entry = queries::open_entry(&host, path).await?;
    let Some(NodeRow::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let held = file_reads::whole(&host, &file).await?;
    Ok(Some(Content::Chunks {
        size: held.size,
        chunks: held.blobs(),
    }))
}

impl Form {
    pub(crate) fn reads_what_it_copies(&mut self, path: String, cx: &mut Context<Self>) {
        let read = held_at(cx.host(), path.clone());
        cx.see_out(read, move |form, held, cx| form.copies(&path, held, cx));
    }

    fn copies(&mut self, path: &str, held: Result<Option<Content>, Error>, cx: &mut Context<Self>) {
        if self.stopped(cx) {
            return;
        }
        match held {
            Ok(Some(content)) => {
                self.contents.push(content);
                self.send(cx);
            }
            Ok(None) => self.ends_unlanded(words::not_there(path), cx),
            Err(refusal) => self.ends_unlanded(design::sentence(&refusal), cx),
        }
        cx.notify();
    }
}
