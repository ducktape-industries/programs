//! An entry's rows are kept under what its lines spell (`extensions.rs`), which no move changes: a path,
//! with a NUL, which no path holds, and a number after a name whose lines were set apart. Where it
//! stands is found from there, folder by folder: a row says where one moved to, or that it is out.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};

use crate::lines;
use crate::state::{Indexed, MOVED_TO, Went};

const SET_APART: char = '\0';

pub(crate) fn spelled(lines: &[u8]) -> String {
    let step = |step: lines::Step| {
        let name = String::from_utf8_lossy(step.name);
        match step.given {
            Some(given) => format!("/{name}{SET_APART}{given}"),
            None => format!("/{name}"),
        }
    };
    lines::steps(lines).into_iter().map(step).collect()
}

fn name_in(step: &str) -> &str {
    step.split(SET_APART).next().unwrap_or(step)
}

pub(crate) fn path_in(kept: &str) -> String {
    let steps: Vec<&str> = kept.split('/').map(name_in).collect();
    steps.join("/")
}

pub(crate) fn named_at(kept: &str, row: &Indexed) -> String {
    row.named_at.0.clone().unwrap_or_else(|| path_in(kept))
}

/// Entries' places both ways, each folder looked up once: of a question, or of one change before the
/// next changes them.
pub(crate) struct Places<'a> {
    ctx: &'a QueryCtx,
    lines: RefCell<BTreeMap<Vec<String>, Vec<u8>>>,
    paths: RefCell<BTreeMap<String, Option<String>>>,
    newly_asked: Cell<u64>,
}

impl<'a> Places<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Places<'a> {
        Places {
            ctx,
            lines: RefCell::default(),
            paths: RefCell::default(),
            newly_asked: Cell::default(),
        }
    }

    pub(crate) fn newly_asked(&self) -> u64 {
        self.newly_asked.take()
    }

    fn asks(&self) {
        self.newly_asked.set(self.newly_asked.get() + 1);
    }

    fn lines(&self, path: &[String]) -> Result<Vec<u8>, Error> {
        let Some((name, above)) = path.split_last() else {
            return Ok(lines::ROOT.to_vec());
        };
        self.newly_asked.set(self.newly_asked.get() + 2);
        lines::child(self.ctx, &self.lines_of_folder(above)?, name)
    }

    fn lines_of_folder(&self, path: &[String]) -> Result<Vec<u8>, Error> {
        if let Some(lines) = self.lines.borrow().get(path) {
            return Ok(lines.clone());
        }
        let lines = self.lines(path)?;
        self.lines.borrow_mut().insert(path.to_vec(), lines.clone());
        Ok(lines)
    }

    pub(crate) fn kept_at(&self, path: &[String]) -> Result<String, Error> {
        Ok(spelled(&self.lines(path)?))
    }

    pub(crate) fn path_of(&self, kept: &str) -> Result<Option<String>, Error> {
        let Some((above, name)) = kept.rsplit_once('/') else {
            return Ok(Some(String::new()));
        };
        self.asks();
        let (folder, name) = match MOVED_TO.get(self.ctx, &kept.to_owned())? {
            Some(Went::To { folder, name }) => (folder, name),
            Some(Went::Out) => return Ok(None),
            None => (above.to_owned(), name_in(name).to_owned()),
        };
        let folder = self.path_of_folder(folder)?;
        Ok(folder.map(|folder| format!("{folder}/{name}")))
    }

    fn path_of_folder(&self, kept: String) -> Result<Option<String>, Error> {
        if let Some(path) = self.paths.borrow().get(&kept) {
            return Ok(path.clone());
        }
        let path = self.path_of(&kept)?;
        self.paths.borrow_mut().insert(kept, path.clone());
        Ok(path)
    }
}
