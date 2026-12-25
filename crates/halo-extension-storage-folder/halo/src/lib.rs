//! The storage-folder extension's placed code: a storage's bodies as files in the folder its owner
//! named, inside the placement's own or where the computer's operator set that name outside it. All
//! its files are named alike, so whatever keeps one from being written or read keeps every other too.
use std::rc::Rc;

use abi::role::halo::{Contents, WORKDIR, Walked, WorkdirAsk};
use contract::{FOLDER, PROGRAM};
use error::code::NOT_FOUND;
use program::{Ctx, Error, decoded};
use storage_kind::placed::{Bodies, Kind, Settings, Trouble};

pub struct Folder;

pub struct Files {
    ctx: Rc<Ctx>,
    folder: String,
}

impl Files {
    fn at(&self, name: &str) -> String {
        format!("{}/{name}", self.folder)
    }

    async fn asked(&self, ask: WorkdirAsk) -> Result<Vec<u8>, Error> {
        self.ctx.call_raw(WORKDIR, abi::encode(&ask)).await
    }
}

fn trouble(error: Error) -> Trouble {
    Trouble::Place(error.message)
}

/// The folder a person named, by a path that stays inside the placement's.
pub fn named(folder: &str) -> Result<String, String> {
    let inside = folder
        .split('/')
        .all(|part| !matches!(part, "" | "." | ".."));
    match inside {
        true => Ok(folder.to_owned()),
        false => Err(format!(
            "{folder} leads out of this node's halo folder: write a name, such as files, and set that name outside for another disk"
        )),
    }
}

impl Kind for Folder {
    const PROGRAM: &'static str = PROGRAM;
    type Bodies = Files;

    fn reach(ctx: Rc<Ctx>, settings: &Settings) -> Result<Files, String> {
        let folder = named(settings.get(FOLDER).trim_end_matches('/'))?;
        Ok(Files { ctx, folder })
    }
}

impl Bodies for Files {
    async fn put(&self, name: &str, bytes: Vec<u8>) -> Result<(), Trouble> {
        let path = self.at(name);
        let kept = self.asked(WorkdirAsk::Keep { path, bytes }).await;
        kept.map(drop).map_err(trouble)
    }

    async fn get(&self, name: &str) -> Result<Option<Vec<u8>>, Trouble> {
        let path = self.at(name);
        let read = match self.asked(WorkdirAsk::Read { path }).await {
            Err(error) if error.code == NOT_FOUND => return Ok(None),
            read => read.map_err(trouble)?,
        };
        let contents: Contents = decoded(WORKDIR, "Contents", &read).map_err(trouble)?;
        Ok(Some(contents.bytes))
    }

    async fn has(&self, name: &str) -> Result<bool, Trouble> {
        let walk = WorkdirAsk::Walk {
            path: Some(self.at(name)),
            glob: None,
            after: None,
            limit: 1,
        };
        let walked = match self.asked(walk).await {
            Err(error) if error.code == NOT_FOUND => return Ok(false),
            walked => walked.map_err(trouble)?,
        };
        let walked: Walked = decoded(WORKDIR, "Walked", &walked).map_err(trouble)?;
        Ok(!walked.files.is_empty())
    }

    async fn delete(&self, name: &str) -> Result<(), Trouble> {
        let path = self.at(name);
        let deleted = self.asked(WorkdirAsk::Delete { path }).await;
        deleted.map(drop).map_err(trouble)
    }
}

#[cfg(test)]
mod tests {
    use super::named;

    #[test]
    fn a_folder_is_named_inside_the_placements_own() {
        assert_eq!(named("disk/acme-files"), Ok("disk/acme-files".into()));
        for outside in ["", "/mnt/disk", "../else", "disk//files", "."] {
            assert!(named(outside).is_err(), "{outside}");
        }
    }
}
