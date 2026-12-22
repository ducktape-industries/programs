//! What a query's reader sees: the account the key a node verified as the query's signer
//! reads as, and the sealed folders whose read or recover policy admits it. Every path under
//! another sealed folder, and every commit made only there, is answered as if it were not there.
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, Origin, Principal, QueryCtx, unexpected_reply};

use crate::paths::{join, segments};
use crate::sealed::Seal;
use crate::state::DIFFS;
use crate::{SealedFolder, SnapshotRow};

pub(crate) struct Sight<'a> {
    ctx: &'a QueryCtx,
    reader: OnceCell<Option<AccountNumber>>,
    folders: RefCell<BTreeMap<String, bool>>,
}

impl<'a> Sight<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Self {
        Sight {
            ctx,
            reader: OnceCell::new(),
            folders: RefCell::default(),
        }
    }

    fn reader(&self) -> Result<Option<AccountNumber>, Error> {
        if let Some(reader) = self.reader.get() {
            return Ok(*reader);
        }
        let reader = reads_as(self.ctx)?;
        Ok(*self.reader.get_or_init(|| reader))
    }

    fn admits(&self, sealed: &SealedFolder) -> Result<bool, Error> {
        let Some(account) = self.reader()? else {
            return Ok(false);
        };
        for policy in [sealed.read, sealed.recover] {
            if admits(self.ctx, policy, account)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn hides_folder(&self, path: &str) -> Result<bool, Error> {
        if let Some(hidden) = self.folders.borrow().get(path) {
            return Ok(*hidden);
        }
        let hidden = match crate::sealed::at(self.ctx, path)? {
            Some(Seal::Mls(sealed)) => !self.admits(&sealed)?,
            Some(Seal::Personal(folder)) => self.reader()? != Some(folder.account),
            None => false,
        };
        self.folders.borrow_mut().insert(path.to_owned(), hidden);
        Ok(hidden)
    }

    pub(crate) fn hides(&self, path: &[String]) -> Result<bool, Error> {
        for len in 1..=path.len() {
            if self.hides_folder(&join(&path[..len]))? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(crate) fn hides_commit(&self, seq: u64) -> Result<bool, Error> {
        let Some(entries) = DIFFS.get(self.ctx, &seq)? else {
            return Ok(false);
        };
        if entries.is_empty() {
            return Ok(false);
        }
        for entry in entries {
            if !self.hides(&segments(&entry.path)?)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(crate) fn row(&self, row: SnapshotRow) -> Result<SnapshotRow, Error> {
        match self.hides_commit(row.seq)? {
            true => Ok(SnapshotRow {
                author: Principal::Root,
                message: String::new(),
                ..row
            }),
            false => Ok(row),
        }
    }

    pub(crate) fn rows(&self, rows: Vec<SnapshotRow>) -> Result<Vec<SnapshotRow>, Error> {
        rows.into_iter().map(|row| self.row(row)).collect()
    }
}

pub(crate) fn hidden(ctx: &QueryCtx, path: &str) -> Result<bool, Error> {
    match segments(path) {
        Ok(path) => Sight::of(ctx).hides(&path),
        Err(_) => Ok(false),
    }
}

fn reads_as(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    use identity_contract::{Query, Reply};
    let Origin::Signed(key) = &ctx.env().origin else {
        return Ok(None);
    };
    if key.is_empty() {
        return Ok(None);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::ReadsAs { key: key.clone() };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(account) => Ok(account),
        other => Err(unexpected_reply(&identity, "Number", &other)),
    }
}

fn admits(ctx: &QueryCtx, policy: u64, account: AccountNumber) -> Result<bool, Error> {
    let ownership = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Admits { policy, account };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(&ownership, &asked)? {
        ownership_contract::Reply::Admits(admitted) => Ok(admitted),
        other => Err(unexpected_reply(&ownership, "Admits", &other)),
    }
}
