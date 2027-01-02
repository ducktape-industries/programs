//! What this device keeps, beside the wallet key's file: each record sealed under a key only the
//! wallet's seed gives, in a file whose name says nothing of it, and apart for each network and
//! account the key is used on. One command at a time holds the shelf, for two that used one MLS
//! state would seal two messages with one key.
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use error::Error;
use hkdf::Hkdf;
use mls_member::kept;
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

const NAMES: &[u8] = b"ducktape-sealed/names/v1";
const RECORDS: &[u8] = b"ducktape-sealed/records/v1";
const LOCK: &str = "lock";
const NONCE: usize = 24;

type Key = Zeroizing<[u8; 32]>;

pub struct Shelf {
    folder: PathBuf,
    chain: String,
    account: u64,
    names: Key,
    records: Key,
    pub(crate) held: File,
}

/// Closing the file ends its lock only once no other process has it open, as one listing `/proc` does.
impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = self.held.unlock();
    }
}

fn fault(what: &str, error: impl std::fmt::Display) -> Error {
    Error::new(
        "device_store",
        format!("{what} what this device keeps: {error}"),
    )
}

fn derived(seed: &[u8; 32], label: &[u8]) -> Result<Key, Error> {
    let mut key = Key::default();
    let derived = Hkdf::<Sha256>::new(None, seed).expand(label, key.as_mut_slice());
    derived.map_err(|error| fault("cannot open", error))?;
    Ok(key)
}

fn made(folder: &Path) -> io::Result<()> {
    let mut maker = std::fs::DirBuilder::new();
    maker.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700);
    maker.create(folder)
}

/// Waits, once `waits` was told, until no other command holds the shelf.
fn alone(folder: &Path, waits: impl FnOnce()) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    let lock = options.open(folder.join(LOCK))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            waits();
            lock.lock()?;
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }
    Ok(lock)
}

/// The folder a wallet key's shelf stands in: the key's file, named for what it is.
pub fn beside(key: &Path) -> PathBuf {
    key.with_extension("sealed")
}

impl Shelf {
    pub fn open(
        folder: PathBuf,
        chain: String,
        account: u64,
        seed: &[u8; 32],
        waits: impl FnOnce(),
    ) -> Result<Self, Error> {
        made(&folder).map_err(|error| fault("cannot make a place for", error))?;
        let held = alone(&folder, waits).map_err(|error| fault("cannot hold", error))?;
        Ok(Self {
            folder,
            chain,
            account,
            names: derived(seed, NAMES)?,
            records: derived(seed, RECORDS)?,
            held,
        })
    }

    pub fn chain(&self) -> &str {
        &self.chain
    }

    fn file(&self, name: &str) -> PathBuf {
        let mut digest = Sha256::new();
        digest.update(self.names.as_slice());
        digest.update(self.label(name));
        self.folder.join(abi::hex(&digest.finalize()))
    }

    fn label(&self, name: &str) -> String {
        format!("{} {} {name}", self.chain, self.account)
    }

    pub fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let sealed = match std::fs::read(self.file(name)) {
            Ok(sealed) => sealed,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(fault("cannot read", error)),
        };
        let opened = kept::open(&self.records, &self.label(name), &sealed);
        let opened = opened.ok_or_else(|| fault("cannot open", "a file of it was changed"))?;
        Ok(Some(opened))
    }

    pub fn keep(&self, name: &str, plain: &[u8]) -> Result<(), Error> {
        let mut nonce = [0; NONCE];
        getrandom::fill(&mut nonce).map_err(|error| fault("cannot seal", error))?;
        let sealed = kept::seal(&self.records, nonce, &self.label(name), plain)
            .ok_or_else(|| fault("cannot seal", "the cipher refused it"))?;
        let written = self.replace(&self.file(name), &sealed);
        written.map_err(|error| fault("cannot write", error))
    }

    /// Whole or not at all, and on the disk before the op it belongs to is sent.
    fn replace(&self, file: &Path, bytes: &[u8]) -> io::Result<()> {
        let mut written = tempfile::NamedTempFile::new_in(&self.folder)?;
        written.write_all(bytes)?;
        written.as_file().sync_all()?;
        written.persist(file).map_err(|error| error.error)?;
        self.settled()
    }

    #[cfg(unix)]
    fn settled(&self) -> io::Result<()> {
        File::open(&self.folder)?.sync_all()
    }

    #[cfg(not(unix))]
    fn settled(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn remove(&self, name: &str) -> Result<(), Error> {
        match std::fs::remove_file(self.file(name)) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(fault("cannot remove", error)),
            _ => Ok(()),
        }
    }
}
