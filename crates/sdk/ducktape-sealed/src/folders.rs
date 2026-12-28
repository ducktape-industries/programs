//! A person's encrypted folders: their own, which a path with no slash before it is under, and those
//! sealed to a group they read. What a path is under is found before any name below it is sent.
use std::rc::Rc;

use files_contract::delivery::State;
use files_contract::{Change, Layout, NodeRow, Op, PageRequest, SealedState, ask};
use files_sealed::index::Hit;
use files_sealed::settings::custody::{self, Custody};
use files_sealed::settings::{FILES, Seat, open_user_files};
use files_sealed::{
    Below, FilesHost as _, Held, Named, Opened, Protection, Ready, SEALED_MESSAGE, Stands,
    Unwritten, WriteHost as _, below, segments, up_to_date,
};
use mls_view::{Device as _, Store as _, enroll, ready};

use crate::hand::{Hand, Source};
use crate::net::Net;
use crate::person::Person;
use crate::stop::{Stop, typed};

/// What stands in a folder; a folder has no size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: Option<u64>,
}

/// The policies of the ownership program a folder is sealed under, by number.
pub struct Policies {
    pub read: u64,
    pub recover: u64,
    pub audit: u64,
}

fn names_in(path: &str) -> Result<Vec<&str>, Stop> {
    let names: Vec<&str> = path.split('/').filter(|name| !name.is_empty()).collect();
    match names.iter().any(|name| [".", ".."].contains(name)) {
        true => Err(Stop::NotAPath(path.to_owned())),
        false => Ok(names),
    }
}

fn under(folder: &str, names: &[&str]) -> String {
    let mut path = folder.to_owned();
    for name in names {
        path.push('/');
        path.push_str(name);
    }
    path
}

/// A path that starts at the network's top, with one slash before each name.
fn from_the_top(path: &str) -> Result<String, Stop> {
    let names = names_in(path)?;
    match names.is_empty() {
        true => Ok("/".to_owned()),
        false => Ok(under("", &names)),
    }
}

/// Said of a folder whose guard is new: who may write there is ownership's to change.
fn who_writes(folder: &str) -> String {
    let asked = format!(r#"{{"guard_key":{{"path":"{folder}"}}}}"#);
    format!(
        "{folder} is on your default policy, which lets nobody but you write unless you set another. \
         The ownership program's amend_item lets others write there, by the key that `ducktape query \
         ducktape-industries/files {}` tells",
        typed(&asked)
    )
}

fn is_a_folder(named: &Named) -> bool {
    matches!(named.entry.node, NodeRow::Dir { .. })
}

fn entry(path: String, named: &Named) -> Entry {
    let size = match &named.entry.node {
        NodeRow::File { size, .. } => segments::plain_size(*size),
        _ => None,
    };
    Entry { path, size }
}

impl<N: Net> Person<N> {
    async fn registration(&self) -> Result<custody::Device, Stop> {
        let seat = Seat {
            chain: self.folders.chain.clone(),
            account: self.account,
            signer: self.hand.key.clone(),
        };
        Ok(custody::Device::of(&self.hand, seat).await?)
    }

    /// The account's own folder with its key on this device, made where the account has none; what
    /// other devices of the account asked of this one is answered on the way.
    async fn own(&self) -> Result<State, Stop> {
        let device = self.registration().await?;
        loop {
            match custody::hold(&self.hand, &device, FILES, None).await? {
                Custody::Held(keys, passed_over) => {
                    for passed in passed_over {
                        let why = passed.why.message;
                        (self.hand).log(&format!("{} is passed over: {why}", passed.what));
                    }
                    open_user_files(&self.hand, &keys).await?;
                    return Ok(keys.state);
                }
                Custody::Founded | Custody::Rotated(_) => {}
                Custody::Asked(state) => return Err(Stop::KeyAsked(state.folder)),
                Custody::Lost(state) => {
                    return Err(match self.was_given_the_key(&state).await? {
                        true => Stop::KeyElsewhere(state.folder),
                        false => Stop::KeyLost(state.folder),
                    });
                }
            }
        }
    }

    /// Whether this wallet's key was given the folder's, which another app on it may hold still.
    async fn was_given_the_key(&self, state: &State) -> Result<bool, Stop> {
        let mut page = PageRequest::default();
        loop {
            let asked = ask::FolderHolders {
                path: state.folder.clone(),
                page: page.clone(),
            };
            let holders = self.hand.query(asked).await?;
            let mut given = holders.items.into_iter().filter_map(|holder| holder.read());
            if given.any(|holder| holder.device.signer == self.hand.key) {
                return Ok(true);
            }
            match holders.next {
                Some(after) => page.after = Some(after),
                None => return Ok(false),
            }
        }
    }

    /// Starts another folder in the place of one no device opens any more, and names it; what lies in
    /// that one stays as it is, sealed.
    pub async fn starts_again(&self, path: &str) -> Result<String, Stop> {
        if !path.starts_with('/') {
            return self.own_starts_again().await;
        }
        let path = from_the_top(path)?;
        match Protection::at(&self.hand, Some(self.account), &path, "/").await? {
            Some(Protection::Group(state)) => self.group_starts_again(&state).await,
            Some(Protection::Personal(_)) => self.own_starts_again().await,
            Some(Protection::Earlier(state, _)) => Err(Stop::StartedAgain(state.folder)),
            Some(Protection::Account(folder, stands)) => Err(Stop::Shut { folder, stands }),
            None => Err(Stop::NotSealed(path)),
        }
    }

    async fn own_starts_again(&self) -> Result<String, Stop> {
        let device = self.registration().await?;
        let Custody::Lost(state) = custody::hold(&self.hand, &device, FILES, None).await? else {
            return Err(Stop::StillOpens);
        };
        let may_be_elsewhere = self.was_given_the_key(&state).await?;
        let left_to_it = may_be_elsewhere && !(self.takes_over)();
        if left_to_it {
            return Err(Stop::KeyElsewhere(state.folder));
        }
        custody::beside(&self.hand, &device, FILES, state).await?;
        Ok(self.own().await?.folder)
    }

    async fn group_starts_again(&self, state: &SealedState) -> Result<String, Stop> {
        let hand = &self.hand;
        let held = self.member().await?;
        if !files_sealed::lost(hand, state).await? {
            return Err(Stop::StillOpens);
        }
        let to = files_sealed::beside(hand, &state.folder).await?;
        let op = Op::SealFolderBeside {
            path: state.folder.clone(),
            key: state.group.group_id.clone(),
            to: to.clone(),
        };
        let land = async {
            let sealed = hand.landed(op, &to, |sealed| sealed.folder == to).await?;
            sealed.ok_or_else(|| files_sealed::fault("no folder stands beside the lost one yet"))
        };
        files_sealed::sealed_by(hand, &held, &to, land).await?;
        hand.log(&who_writes(&to));
        Ok(to)
    }

    /// This device among those the groups' folders are sealed to.
    async fn member(&self) -> Result<Rc<Held<Hand<N>>>, Stop> {
        let held = ready(&self.hand, &self.folders.slot, self.account).await?;
        self.takes_its_place(&self.hand, &held).await?;
        enroll(&self.hand, &held, &self.hand.key).await?;
        Ok(held)
    }

    async fn whole(&self, path: &str) -> Result<String, Stop> {
        if path.starts_with('/') {
            return from_the_top(path);
        }
        let names = names_in(path)?;
        Ok(under(&self.own().await?.folder, &names))
    }

    /// The seal a path is under, with this device ready to open it.
    async fn seal_over(&self, path: &str) -> Result<Protection, Stop> {
        let seal = Protection::at(&self.hand, Some(self.account), path, "/").await?;
        match seal.ok_or_else(|| Stop::NotSealed(path.to_owned()))? {
            Protection::Personal(_) => Ok(Protection::Personal(self.own().await?)),
            Protection::Group(state) => {
                self.member().await?;
                Ok(Protection::Group(state))
            }
            other => Ok(other),
        }
    }

    async fn open<'r>(
        &self,
        ready: &'r Ready<'_, Hand<N>>,
        folder: &str,
    ) -> Result<Opened<'r, Hand<N>>, Stop> {
        let opened = ready.open(&self.hand).await?;
        opened.map_err(|stands| Stop::Shut {
            folder: folder.to_owned(),
            stands,
        })
    }

    /// What stands in a folder, or the file a path names, and how the folder's readers stand.
    pub async fn list(&self, path: &str) -> Result<(Vec<Entry>, Stands), Stop> {
        let path = self.whole(path).await?;
        let seal = self.seal_over(&path).await?;
        let ready = seal.prepare(&self.hand, Some(&self.folders)).await?;
        let opened = self.open(&ready, seal.folder()).await?;
        let stands = seal.stands(&self.hand).await?;
        if path != seal.folder() {
            let found = opened.entry(&self.hand, &path).await?;
            let found = found.ok_or_else(|| Stop::NothingAt(path.clone()))?;
            if !is_a_folder(&found) {
                return Ok((vec![entry(path, &found)], stands));
            }
        }
        let below = below(seal.folder(), &path).unwrap_or_default();
        let named = opened.list(&self.hand, &below).await?;
        let named = named.iter();
        let entries = named.map(|named| entry(under(&path, &[&named.name]), named));
        Ok((entries.collect(), stands))
    }

    pub async fn get(&self, path: &str) -> Result<Vec<u8>, Stop> {
        let path = self.whole(path).await?;
        let seal = self.seal_over(&path).await?;
        let ready = seal.prepare(&self.hand, Some(&self.folders)).await?;
        let opened = self.open(&ready, seal.folder()).await?;
        if path == seal.folder() {
            return Err(Stop::IsAFolder(path));
        }
        let found = opened.entry(&self.hand, &path).await?;
        let found = found.ok_or_else(|| Stop::NothingAt(path.clone()))?;
        if is_a_folder(&found) {
            return Err(Stop::IsAFolder(path));
        }
        let (bytes, _) = opened.read(&self.hand, &found, u64::MAX).await?;
        Ok(bytes)
    }

    pub async fn find(&self, folder: &str, words: &str) -> Result<Vec<(String, Hit)>, Stop> {
        let path = self.whole(folder).await?;
        let seal = self.seal_over(&path).await?;
        let ready = seal.prepare(&self.hand, Some(&self.folders)).await?;
        let found = ready.search(&self.hand, words).await?;
        let folder = seal.folder();
        let found = found.map_err(|stands| Stop::Shut {
            folder: folder.to_owned(),
            stands,
        })?;
        let named = found.into_iter().map(|hit| {
            let names: Vec<&str> = hit.names.iter().map(String::as_str).collect();
            (under(folder, &names), hit)
        });
        let is_asked = |path_of: &String| files_sealed::inside(&path, path_of);
        Ok(named.filter(|(path_of, _)| is_asked(path_of)).collect())
    }

    /// One commit below the seal `path` is under, of what `changes` makes of the folder as it
    /// stands. The commit names the head it was made on, so what moved since is not written over.
    async fn commit(
        &self,
        path: &str,
        message: Option<&str>,
        changes: impl AsyncFnOnce(&Opened<'_, Hand<N>>) -> Result<Vec<Below<Source>>, Stop>,
    ) -> Result<(), Stop> {
        let hand = &self.hand;
        let folder = self.seal_over(path).await?.folder().to_owned();
        let seal = up_to_date(hand, &self.folders, &folder).await?;
        let seal = seal.ok_or_else(|| Stop::NotSealed(folder.clone()))?;
        let message = match (message, &seal) {
            (None, _) => SEALED_MESSAGE,
            (Some(message), Protection::Group(_)) => message,
            (Some(_), _) => return Err(Stop::MessageIsPublic),
        };
        let ready = seal.prepare(hand, Some(&self.folders)).await?;
        let opened = self.open(&ready, &folder).await?;
        let head = hand.query(ask::Head).await?.map(|row| row.id);
        let changes = changes(&opened).await?;
        let sealed = opened.sealed(hand, changes).await;
        let sealed = sealed.map_err(|unwritten| match unwritten {
            Unwritten::NotBelow => Stop::StaysInItsFolder(folder.clone()),
            Unwritten::Gone(path) => Stop::NothingAt(path),
            Unwritten::Refused(refusal) => Stop::Failed(refusal),
        })?;
        hand.submit_files(opened.op(head, message, sealed)).await?;
        hand.leaves_what_it_put().await;
        Ok(())
    }

    /// Whether `path` is free to be made: its folder is there and nothing has its name.
    async fn standing(
        &self,
        opened: &Opened<'_, Hand<N>>,
        path: &str,
    ) -> Result<Option<Named>, Stop> {
        let (folder, _) = path.rsplit_once('/').unwrap_or_default();
        if path == opened.folder {
            return Err(Stop::IsAFolder(path.to_owned()));
        }
        if !files_sealed::inside(&opened.folder, path) {
            return Err(Stop::StaysInItsFolder(opened.folder.clone()));
        }
        if folder != opened.folder {
            let holds = opened.entry(&self.hand, folder).await?;
            if !holds.is_some_and(|holds| is_a_folder(&holds)) {
                return Err(Stop::NothingAt(folder.to_owned()));
            }
        }
        Ok(opened.entry(&self.hand, path).await?)
    }

    async fn free(&self, opened: &Opened<'_, Hand<N>>, path: &str) -> Result<(), Stop> {
        match self.standing(opened, path).await? {
            Some(_) => Err(Stop::Taken(path.to_owned())),
            None => Ok(()),
        }
    }

    pub async fn put(
        &self,
        plain: Source,
        path: &str,
        replaces: bool,
        message: Option<&str>,
    ) -> Result<(), Stop> {
        let path = self.whole(path).await?;
        let changes = async |opened: &Opened<'_, Hand<N>>| {
            let path = path.clone();
            match self.standing(opened, &path).await? {
                Some(there) if is_a_folder(&there) => Err(Stop::IsAFolder(path)),
                Some(_) if !replaces => Err(Stop::Taken(path)),
                _ => Ok(vec![Below::Put { path, plain }]),
            }
        };
        self.commit(&path, message, changes).await
    }

    pub async fn mkdir(&self, path: &str, message: Option<&str>) -> Result<(), Stop> {
        let path = self.whole(path).await?;
        let changes = async |opened: &Opened<'_, Hand<N>>| {
            self.free(opened, &path).await?;
            let path = path.clone();
            Ok(vec![Below::Mkdir { path }])
        };
        self.commit(&path, message, changes).await
    }

    pub async fn rename(&self, from: &str, to: &str, message: Option<&str>) -> Result<(), Stop> {
        let (from, to) = (self.whole(from).await?, self.whole(to).await?);
        let changes = async |opened: &Opened<'_, Hand<N>>| {
            self.free(opened, &to).await?;
            let (from, to) = (from.clone(), to.clone());
            Ok(vec![Below::Move { from, to }])
        };
        self.commit(&from, message, changes).await
    }

    pub async fn remove(&self, path: &str, all: bool, message: Option<&str>) -> Result<(), Stop> {
        let path = self.whole(path).await?;
        let changes = async |opened: &Opened<'_, Hand<N>>| {
            let path = path.clone();
            let there = self.standing(opened, &path).await?;
            let there = there.ok_or_else(|| Stop::NothingAt(path.clone()))?;
            let has_to_be_empty = is_a_folder(&there) && !all;
            if has_to_be_empty {
                let below = below(&opened.folder, &path).unwrap_or_default();
                if !opened.list(&self.hand, &below).await?.is_empty() {
                    return Err(Stop::HoldsMore(path));
                }
            }
            Ok(vec![Below::Remove { path }])
        };
        self.commit(&path, message, changes).await
    }

    pub async fn seal_folder(
        &self,
        path: &str,
        policies: Policies,
        layout: Layout,
    ) -> Result<(), Stop> {
        let path = self.whole(path).await?;
        let over = Protection::at(&self.hand, Some(self.account), &path, "/").await?;
        if let Some(over) = over {
            return Err(Stop::SealedAlready(over.folder().to_owned()));
        }
        let hand = &self.hand;
        let held = self.member().await?;
        let mut ops = self.lacks_for_a_seal(&path).await?;
        let has_a_new_guard = ops.iter().any(|op| matches!(op, Op::Guard { .. }));
        let Policies {
            read,
            recover,
            audit,
        } = policies;
        ops.push(Op::SealFolder {
            path: path.clone(),
            read,
            recover,
            audit,
            layout,
        });
        let land = async {
            let sealed = hand.landed_as_one(&ops, &path, |sealed| sealed.folder == path);
            let sealed = sealed.await?;
            sealed.ok_or_else(|| files_sealed::fault("no block shows the folder encrypted yet"))
        };
        files_sealed::sealed_by(hand, &held, &path, land).await?;
        if has_a_new_guard {
            hand.log(&who_writes(&path));
        }
        Ok(())
    }

    /// The ops that give a path what its seal asks for: a folder where nothing stands, and a guard of
    /// its own. They go as one act with the seal, so a refused seal leaves who writes there as it was.
    async fn lacks_for_a_seal(&self, path: &str) -> Result<Vec<Op>, Stop> {
        let (hand, path) = (&self.hand, path.to_owned());
        let mut ops = Vec::new();
        let stat = ask::Stat {
            path: path.clone(),
            at: None,
        };
        let (_, there) = hand.query(stat).await?;
        if there.is_none() {
            ops.push(Op::Commit {
                base: None,
                message: "Make a folder".to_owned(),
                changes: vec![Change::Mkdir { path: path.clone() }],
            });
        }
        let guarded = hand.query(ask::Guarded { path: path.clone() }).await?;
        if guarded.as_ref() != Some(&path) {
            ops.push(Op::Guard { path });
        }
        Ok(ops)
    }

    /// Lets in whom a folder's policy reads it by and holds no key yet, and shuts out who left.
    pub async fn brings_readers_up(&self, folder: &str) -> Result<(), Stop> {
        let path = self.whole(folder).await?;
        match self.seal_over(&path).await? {
            Protection::Group(state) => {
                let held = self.member().await?;
                files_sealed::commit(&self.hand, &held, &state.folder).await?;
                Ok(())
            }
            other => Err(Stop::OneReader(other.folder().to_owned())),
        }
    }
}
