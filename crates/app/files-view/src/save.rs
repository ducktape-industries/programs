//! Download: the open file's name and chunks handed to the host's `file.save`, which keeps it where
//! the device keeps downloads. Offered while the file's read holds its chunks: a plain file, never
//! a sealed one, whose chunks are ciphertext.
use view::methods::{FileSave, SaveFile};
use view::prelude::*;

use crate::Files;
use crate::state::{Note, Route, name_of};

impl Files {
    pub(crate) fn file_to_save(&self) -> Option<SaveFile> {
        let Route::File(path) = self.page() else {
            return None;
        };
        let blobs = self.file_at(path)?.chunks.clone()?;
        Some(SaveFile {
            name: name_of(path).to_owned(),
            blobs,
        })
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.file_to_save() else {
            return;
        };
        let path = self.page().path();
        if !self.saving.insert(path.clone()) {
            return;
        }
        let name = file.name.clone();
        let ask = cx.host().ask::<FileSave>(file);
        cx.land(ask, move |view, saved, cx| {
            view.saving.remove(&path);
            cx.notify();
            match saved {
                Ok(true) => view.did(Note::Saved(name), cx),
                Ok(false) => {}
                Err(refusal) => view.note = Some(Note::Refused(design::sentence(&refusal))),
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving.contains(&self.page().path())
    }
}
