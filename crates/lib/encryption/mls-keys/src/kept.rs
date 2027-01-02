//! The member kept by the one who holds it: its device secret, state key and sealed state in a
//! store handed in with each use, every change made in a turn that first reloads what another
//! instance kept, saved as the turn ends.
use std::cell::{Cell, RefCell};

use error::Error;
use futures::lock::{Mutex, MutexGuard};
use mls_member::{GroupIdOf, Member, Refused, form};

use crate::{Agreement, Binding, Committed, Ending, Heard, Keys, LATER_FORM, Offered, Unconfirmed};

const NONCE: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    pub device_secret: &'static str,
    pub state_key: &'static str,
    pub state: &'static str,
}

#[allow(async_fn_in_trait)]
pub trait Store {
    type Turn;

    async fn random32(&self) -> Result<[u8; 32], Error>;
    async fn secret(&self, name: &str) -> Result<[u8; 32], Error>;
    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error>;
    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error>;
    async fn remove(&self, name: &str) -> Result<(), Error>;
    async fn shares_turns(&self) -> bool;
    async fn turn(&self, name: &str) -> Result<Self::Turn, Error>;
    async fn lend(&self, _group: Vec<u8>, _reader: Option<Vec<u8>>) -> Result<(), Error> {
        Ok(())
    }
    /// The keys its program lends beside those readers, whole each time: none takes them back.
    async fn lend_keys(&self, _keys: Option<Vec<u8>>) -> Result<(), Error> {
        Ok(())
    }
    fn log(&self, line: &str);
}

pub struct Kept {
    names: Names,
    pub chain: Vec<u8>,
    pub account: u64,
    group_id: GroupIdOf,
    pub agreement: Agreement,
    key: [u8; 32],
    member: RefCell<Member>,
    kept: RefCell<Option<Vec<u8>>>,
    shares: bool,
    alone: Mutex<()>,
    turns: Cell<u32>,
    unsaved: Cell<bool>,
}

pub struct KeptAt<'a, S> {
    pub kept: &'a Kept,
    pub store: &'a S,
}

pub struct Turn<'a, S: Store> {
    kept: &'a Kept,
    store: &'a S,
    _device: Option<S::Turn>,
    _alone: Option<MutexGuard<'a, ()>>,
    ended: bool,
}

impl<S: Store> Ending for Turn<'_, S> {
    async fn end(mut self) -> Result<(), Error> {
        self.ended = true;
        self.kept.leave(self.store).await
    }
}

impl<S: Store> Drop for Turn<'_, S> {
    fn drop(&mut self) {
        if !self.ended {
            self.kept.turns.set(self.kept.turns.get().saturating_sub(1));
        }
    }
}

pub(crate) fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealing: {what}"))
}

fn refused(refusal: Refused) -> Error {
    fault(refusal.0)
}

impl Kept {
    pub async fn open<S: Store>(
        store: &S,
        names: Names,
        chain: Vec<u8>,
        account: u64,
        group_id: GroupIdOf,
    ) -> Result<Self, Error> {
        if !mls_member::random::seeded() {
            mls_member::random::seed(store.random32().await?);
        }
        let shares = store.shares_turns().await;
        let device = match shares {
            true => Some(store.turn(names.state).await?),
            false => None,
        };
        let agreement = Agreement::of(store.secret(names.device_secret).await?);
        let key = store.secret(names.state_key).await?;
        let kept = store.kept(names.state).await?;
        let opened =
            (kept.as_deref()).and_then(|kept| mls_member::kept::open(&key, names.state, kept));
        let kept_does_not_open = kept.is_some() && opened.is_none();
        if kept_does_not_open {
            store.log("sealing: the kept MLS state does not open under this device's key, so this device starts a new member");
        }
        let member = match &opened {
            Some(bytes) => Member::load(&chain, account, group_id, bytes),
            None => Member::new(&chain, account, group_id),
        };
        let held = Kept {
            member: RefCell::new(member.map_err(refused)?),
            kept: RefCell::new(kept.filter(|_| opened.is_some())),
            names,
            chain,
            account,
            group_id,
            agreement,
            key,
            shares,
            alone: Mutex::default(),
            turns: Cell::new(0),
            unsaved: Cell::new(false),
        };
        if opened.is_none() {
            held.save(store).await?;
        }
        drop(device);
        Ok(held)
    }

    pub fn at<'a, S>(&'a self, store: &'a S) -> KeptAt<'a, S> {
        KeptAt { kept: self, store }
    }

    pub async fn enter<S: Store>(&self, store: &S) -> Result<Option<S::Turn>, Error> {
        let device = match self.shares {
            true => Some(store.turn(self.names.state).await?),
            false => None,
        };
        if self.shares {
            self.reload(store).await?;
        }
        self.turns.set(self.turns.get() + 1);
        Ok(device)
    }

    pub async fn leave<S: Store>(&self, store: &S) -> Result<(), Error> {
        let last = self.turns.get() == 1;
        let save_now = last && self.unsaved.get();
        let saved = match save_now {
            true => self.save(store).await,
            false => Ok(()),
        };
        self.turns.set(self.turns.get().saturating_sub(1));
        saved
    }

    async fn reload<S: Store>(&self, store: &S) -> Result<(), Error> {
        let kept = store.kept(self.names.state).await?;
        if *self.kept.borrow() == kept {
            return Ok(());
        }
        let Some(sealed) = kept.as_deref() else {
            return Ok(());
        };
        let bytes =
            mls_member::kept::open(&self.key, self.names.state, sealed).ok_or_else(|| {
                fault("the MLS state another instance kept does not open under this device's key")
            })?;
        let member = Member::load(&self.chain, self.account, self.group_id, &bytes);
        *self.member.borrow_mut() = member.map_err(refused)?;
        *self.kept.borrow_mut() = kept;
        self.unsaved.set(false);
        Ok(())
    }

    fn sealed(&self, label: &str, plain: &[u8]) -> Result<Vec<u8>, Error> {
        let nonce =
            mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))?;
        mls_member::kept::seal(&self.key, nonce, label, plain)
            .ok_or_else(|| fault("could not seal"))
    }

    async fn save<S: Store>(&self, store: &S) -> Result<(), Error> {
        let bytes = self.member.borrow().kept();
        let sealed = self.sealed(self.names.state, &bytes)?;
        store.keep(self.names.state, sealed.clone()).await?;
        *self.kept.borrow_mut() = Some(sealed);
        self.unsaved.set(false);
        Ok(())
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut Member) -> Result<T, Refused>,
    ) -> Result<T, Error> {
        if self.turns.get() == 0 {
            return Err(fault("a change to the member is made in its turn"));
        }
        self.unsaved.set(true);
        change(&mut self.member.borrow_mut()).map_err(refused)
    }

    fn read<T>(&self, read: impl FnOnce(&Member) -> T) -> T {
        read(&self.member.borrow())
    }

    fn group_of(&self, place: &str) -> Vec<u8> {
        self.read(|member| member.group_of(place))
    }
}

pub async fn keep_sealed<S: Store>(
    store: &S,
    state_key: &str,
    label: &str,
    plain: &[u8],
) -> Result<(), Error> {
    if !mls_member::random::seeded() {
        mls_member::random::seed(store.random32().await?);
    }
    let key = store.secret(state_key).await?;
    let nonce =
        mls_member::random::bytes::<NONCE>().ok_or_else(|| fault("no randomness seeded"))?;
    let sealed =
        mls_member::kept::seal(&key, nonce, label, plain).ok_or_else(|| fault("could not seal"))?;
    store.keep(label, sealed).await
}

pub async fn kept_sealed<S: Store>(
    store: &S,
    state_key: &str,
    label: &str,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(sealed) = store.kept(label).await? else {
        return Ok(None);
    };
    let key = store.secret(state_key).await?;
    Ok(mls_member::kept::open(&key, label, &sealed))
}

impl<S: Store> Keys for KeptAt<'_, S> {
    type Turn<'b>
        = Turn<'b, S>
    where
        Self: 'b;

    async fn turn(&self) -> Result<Self::Turn<'_>, Error> {
        let alone = match self.kept.shares {
            true => None,
            false => Some(self.kept.alone.lock().await),
        };
        let device = self.kept.enter(self.store).await?;
        Ok(Turn {
            kept: self.kept,
            store: self.store,
            _device: device,
            _alone: alone,
            ended: false,
        })
    }

    async fn signature_key(&self) -> Result<[u8; 32], Error> {
        Ok(self.kept.read(Member::signature_key))
    }

    async fn agreement(&self) -> Result<[u8; 32], Error> {
        Ok(self.kept.agreement.public)
    }

    async fn unwrap(
        &self,
        wrapped: Vec<u8>,
        channel: String,
        epoch: u64,
    ) -> Result<Option<[u8; 32]>, Error> {
        let at = seal::WrapContext {
            channel_id: &channel,
            epoch,
        };
        Ok(seal::unwrap(&self.kept.agreement.secret, &wrapped, &at).ok())
    }

    async fn seal(&self, label: String, plain: Vec<u8>) -> Result<Vec<u8>, Error> {
        self.kept.sealed(&label, &plain)
    }

    async fn open(&self, label: String, sealed: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        Ok(mls_member::kept::open(&self.kept.key, &label, &sealed))
    }

    async fn key_packages(&self, count: u32) -> Result<(Vec<Vec<u8>>, Vec<u8>), Error> {
        self.kept.change(|member| {
            let one_time: Result<Vec<Vec<u8>>, Refused> =
                (0..count).map(|_| member.key_package(false)).collect();
            Ok((one_time?, member.key_package(true)?))
        })
    }

    async fn last_resort(&self, key_package: Vec<u8>) -> Result<Option<bool>, Error> {
        Ok(self.kept.read(|member| member.last_resort(&key_package)))
    }

    async fn holds_key(&self, key: [u8; 32]) -> Result<bool, Error> {
        Ok(self.kept.read(|member| member.holds_key(&key)))
    }

    async fn epoch(&self, place: String) -> Result<Option<u64>, Error> {
        Ok(self.kept.read(|member| member.epoch(&place)))
    }

    async fn leaf(&self, place: String) -> Result<Option<u32>, Error> {
        Ok(self.kept.read(|member| member.leaf(&place)))
    }

    async fn forget(&self, place: String) -> Result<(), Error> {
        self.store.lend(self.kept.group_of(&place), None).await?;
        self.kept.change(|member| {
            member.forget(&place);
            Ok(())
        })
    }

    async fn join(&self, place: String, welcome: Vec<u8>) -> Result<(), Error> {
        self.kept.change(|member| member.join(&place, &welcome))
    }

    async fn pending(&self, place: String) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.kept.read(|member| member.pending(&place)))
    }

    async fn settle(&self, place: String, landed: bool) -> Result<(), Error> {
        self.kept.change(|member| member.settle(&place, landed))
    }

    async fn hear(&self, place: String, sent: Vec<u8>) -> Result<Heard, Error> {
        self.kept.change(|member| {
            Ok(match member.hear(&place, &sent) {
                Ok(heard) => Heard::from(heard),
                Err(_) => Heard::Unheard,
            })
        })
    }

    async fn found(&self, place: String) -> Result<(), Error> {
        self.kept.change(|member| member.found(&place))
    }

    async fn snapshot(&self, place: String) -> Result<Vec<u8>, Error> {
        self.kept
            .read(|member| member.snapshot(&place))
            .map_err(refused)
    }

    async fn export(&self, place: String, label: String, len: u32) -> Result<Vec<u8>, Error> {
        let exported = self
            .kept
            .read(|member| member.export(&place, &label, len as usize));
        exported.map_err(refused)
    }

    async fn export_pending(
        &self,
        place: String,
        label: String,
        len: u32,
    ) -> Result<Vec<u8>, Error> {
        let exported =
            (self.kept).read(|member| member.export_pending(&place, &label, len as usize));
        exported.map_err(refused)
    }

    async fn advertises(&self, place: String) -> Result<bool, Error> {
        Ok(self.kept.read(|member| member.advertises(&place)))
    }

    async fn advertise(&self, place: String) -> Result<Committed, Error> {
        self.kept.change(|member| member.advertise(&place))
    }

    async fn propose(
        &self,
        place: String,
        adds: Vec<Vec<u8>>,
        removes: Vec<u32>,
    ) -> Result<Committed, Error> {
        self.kept
            .change(|member| member.propose(&place, &adds, &removes))
    }

    async fn propose_emulated(
        &self,
        place: String,
        emulation: Vec<u8>,
        rotate: Option<[u8; 32]>,
        adds: Vec<Vec<u8>>,
        removes: Vec<u32>,
    ) -> Result<Committed, Error> {
        self.kept
            .change(|member| member.propose_emulated(&place, &emulation, rotate, &adds, &removes))
    }

    async fn emulate(&self, devices: String) -> Result<Vec<u8>, Error> {
        self.kept.change(|member| member.emulate(&devices))
    }

    async fn account_key(&self) -> Result<([u8; 32], Vec<u8>), Error> {
        self.kept.read(Member::account_key).map_err(refused)
    }

    async fn hold_account_key(&self, held: Vec<u8>) -> Result<[u8; 32], Error> {
        self.kept.change(|member| member.hold_account_key(&held))
    }

    async fn account_key_packages(
        &self,
        key: [u8; 32],
        emulation: Vec<u8>,
        count: u32,
    ) -> Result<(Vec<Vec<u8>>, Vec<u8>), Error> {
        self.kept
            .change(|member| member.account_key_packages(&key, &emulation, count as usize))
    }

    async fn shared(&self, place: String) -> Result<bool, Error> {
        Ok(self.kept.read(|member| member.shared(&place)))
    }

    async fn bound(&self, place: String) -> Result<bool, Error> {
        Ok(self.kept.read(|member| member.bound(&place)))
    }

    async fn all_vc(&self, place: String) -> Result<bool, Error> {
        Ok(self.kept.read(|member| member.all_vc(&place)))
    }

    async fn cursor(&self, place: String) -> Result<u64, Error> {
        Ok(self.kept.read(|member| member.cursor(&place)))
    }

    async fn read_to(&self, place: String, seq: u64) -> Result<(), Error> {
        self.kept.change(|member| {
            member.read_to(&place, seq);
            Ok(())
        })
    }

    async fn retain(&self, devices: String, upload: Vec<u8>) -> Result<(), Error> {
        let retained = (self.kept).change(|member| member.retain(&devices, &upload));
        retained.map_err(|refusal| match form::is_later(&upload) {
            true => Error::new(LATER_FORM, refusal.message),
            false => refusal,
        })
    }

    async fn say(&self, place: String, plain: Vec<u8>) -> Result<Vec<u8>, Error> {
        self.kept.change(|member| member.say(&place, &plain))
    }

    async fn say_unconfirmed(&self, place: String, plain: Vec<u8>) -> Result<Unconfirmed, Error> {
        self.kept.change(|member| {
            member
                .say_unconfirmed(&place, &plain)
                .map(Unconfirmed::from)
        })
    }

    async fn confirm(&self, place: String, epoch: u64, generation: u32) -> Result<(), Error> {
        self.kept
            .change(|member| member.confirm(&place, epoch, generation))
    }

    async fn adopt(&self, place: String, snapshot: Vec<u8>) -> Result<(), Error> {
        self.kept.change(|member| member.adopt(&place, &snapshot))
    }

    async fn binding(&self, place: String) -> Result<Option<Binding>, Error> {
        Ok(self
            .kept
            .read(|member| member.binding(&place).map(Binding::from)))
    }

    async fn share(&self, emulation: Vec<u8>) -> Result<Vec<u8>, Error> {
        self.kept
            .read(|member| member.share(&emulation))
            .map_err(refused)
    }

    async fn emulations(&self) -> Result<Vec<Vec<u8>>, Error> {
        Ok(self.kept.read(Member::emulations))
    }

    async fn name_group(&self, place: String, group_id: Vec<u8>) -> Result<(), Error> {
        let is_named = |member: &Member| member.is_named(&place, &group_id);
        if self.kept.read(is_named) {
            return Ok(());
        }
        self.kept.change(|member| {
            member.name_group(&place, &group_id);
            Ok(())
        })
    }

    async fn join_added(
        &self,
        place: String,
        welcome: Vec<u8>,
        commit: Vec<u8>,
    ) -> Result<(), Error> {
        self.kept
            .change(|member| member.join_added(&place, &welcome, &commit))
    }

    async fn account_packages(
        &self,
        key: [u8; 32],
        emulation: Vec<u8>,
        count: u32,
    ) -> Result<Offered, Error> {
        self.kept.change(|member| {
            let made = member.account_packages(&key, &emulation, count as usize)?;
            Ok(made.into())
        })
    }

    async fn hold_package(&self, opened_by: Vec<u8>) -> Result<(), Error> {
        self.kept.change(|member| member.hold_package(&opened_by))
    }

    async fn lend(&self, place: String) -> Result<(), Error> {
        let reader = self.kept.read(|member| member.reader(&place));
        let group = self.kept.group_of(&place);
        self.store.lend(group, Some(reader.map_err(refused)?)).await
    }

    async fn lend_keys(&self, keys: Option<Vec<u8>>) -> Result<(), Error> {
        self.store.lend_keys(keys).await
    }
}
