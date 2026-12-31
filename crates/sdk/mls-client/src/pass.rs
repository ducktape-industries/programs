//! A pass of this device over its account's key. It reads how the group stands, does the first thing
//! there is to do and reads again, until nothing is left for it: it offers itself, starts a group where
//! nobody is left in one, follows the one that stands, brings the others in and those who left out, and
//! seals what no row gives to a device that joins later.
use std::cell::Cell;
use std::collections::BTreeSet;

use error::Error;
use mls_contract::{
    AccountNumber, Carried, EPOCH_LABEL, ForWords, KeyGroup, MOST_ASKED, NextKey, Op, SealedSecret,
    Seats, Under, Version, WaitingWords, ask, place, words_bound_to,
};
use mls_groups::place_at;
use mls_keys::{Ending as _, Keys as _, Store as _};
use mls_view::{Add, Device as _, KEY_PACKAGES, Program as _, fault, ready};
use program::abi::encode;
use seal::account::{Opening, SCHEME, earlier};
use seal::{KEY, hybrid, recovery};

use crate::secrets::{self, Kept, Sealed, Secret, random};
use crate::{Client, Held, Holder, Mls, Slot, as_group, every};

/// The turn a pass is run in, of this device's windows and of its notifier.
const PASS: &str = "account/pass";
/// The mark that this MLS state has stood as its signing key's offer. It is a part of that state, so one
/// made anew has none.
const HAS_OFFERED: &str = "has offered";

/// How this device stands once a pass finds nothing more for it to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// It has the account's key, and gets the next one as it is made.
    Within,
    /// It has the account's key, as recovery words gave it, and another device has to be on to bring it in
    /// before the next one is made.
    Opens,
    /// Another device of the account has to be on, to bring it in or to hand it the key.
    Waits,
    /// Another app offers itself under this device's signing key, and this one stays out.
    AnotherApp,
    /// This device's place in the group goes on somewhere else: the same app runs on another computer,
    /// or this one came back from an old copy.
    SameAppElsewhere,
}

enum Next {
    Stands(Stands),
    Sends(Vec<Op>),
}

/// What a pass goes by: while it stays as it was read, there is nothing new for this device to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptBy {
    group: KeyGroup,
    versions: Vec<Version>,
    at_epoch: Vec<SealedSecret>,
    words: Vec<WaitingWords>,
}

impl KeptBy {
    pub fn group(&self) -> &KeyGroup {
        &self.group
    }
}

pub async fn kept_by<C: Client>(
    host: &C,
    account: AccountNumber,
    signer: &[u8],
) -> Result<KeptBy, Error> {
    let group = host.query(ask::Group { account }).await?;
    let at_epoch = match &group.seats {
        Some(seats) => at_epoch(host, account, (seats.generation, seats.epoch)).await?,
        None => Vec::new(),
    };
    Ok(KeptBy {
        versions: versions(host, account).await?,
        words: words_to_seal(host, account, signer).await?,
        at_epoch,
        group,
    })
}

/// Runs this device's pass. `pressed_over` is how it stood as its person pressed to go on without
/// waiting: over [`Stands::AnotherApp`] this app takes the other one's place, over what else waits it
/// starts the group anew. A press does that once, and nothing where the device stands otherwise.
pub async fn enter<H: Holder>(
    host: &H::Host,
    slot: &Slot<H>,
    me: AccountNumber,
    signer: &[u8],
    pressed_over: Option<Stands>,
) -> Result<Stands, Error> {
    let held = ready(host, slot, me).await?;
    let _alone = held.local.alone.lock().await;
    let turn = match host.shares_turns().await {
        true => Some(host.turn(PASS).await?),
        false => None,
    };
    let pass = Pass::<H> {
        host,
        held: &held,
        signer,
        pressed_over: Cell::new(pressed_over),
    };
    let ended = pass.runs().await;
    drop(turn);
    ended
}

async fn at_epoch<C: Client>(
    host: &C,
    account: AccountNumber,
    (generation, epoch): (u64, u64),
) -> Result<Vec<SealedSecret>, Error> {
    let asked = ask::AtEpoch {
        account,
        generation,
        epoch,
    };
    host.query(asked).await
}

/// Every version there was, the newest first.
async fn versions<C: Client>(host: &C, account: AccountNumber) -> Result<Vec<Version>, Error> {
    every(host, |page| ask::Versions { account, page }).await
}

/// Whether a version of the account's key is handed on to whichever device has the newest: each holds the
/// one before, but where a device that never had that made the next.
pub async fn is_handed_on<C: Client>(
    host: &C,
    account: AccountNumber,
    version: u32,
) -> Result<bool, Error> {
    let mut reached = BTreeSet::new();
    for stands in versions(host, account).await? {
        let is_newest = reached.is_empty();
        let is_under_one = (stands.under.iter()).any(|under| reached.contains(&under.later));
        if is_newest | is_under_one {
            reached.insert(stands.key.version);
        }
    }
    Ok(reached.contains(&version))
}

async fn words_to_seal<C: Client>(
    host: &C,
    account: AccountNumber,
    device: &[u8],
) -> Result<Vec<WaitingWords>, Error> {
    let asked = |page| ask::WordsToSeal {
        account,
        device: device.to_vec(),
        page,
    };
    every(host, asked).await
}

fn as_key(bytes: Vec<u8>) -> Result<Secret, Error> {
    bytes
        .try_into()
        .map_err(|_| fault("the key of an epoch is not 32 bytes"))
}

/// What one reading of the account's group says, with the secrets this device has after it.
struct Read<'a> {
    group: &'a KeyGroup,
    versions: Vec<Version>,
    /// The rows of the epoch this device stands in, and that epoch's key.
    here: Option<(Vec<SealedSecret>, Secret)>,
    kept: Kept,
}

struct Pass<'a, H: Holder> {
    host: &'a H::Host,
    held: &'a Held<H>,
    signer: &'a [u8],
    pressed_over: Cell<Option<Stands>>,
}

impl<H: Holder> Pass<'_, H> {
    fn account(&self) -> AccountNumber {
        self.held.account
    }

    fn place(&self, generation: u64) -> String {
        place_at(&place(self.account()), generation)
    }

    fn sealed(&self, version: u32) -> Sealed<'_> {
        Sealed {
            network: &self.held.chain,
            account: self.account(),
            version,
        }
    }

    /// Whether the person pressed over how this pass finds the device, which uses the press up.
    fn is_pressed_over(&self, found: Stands) -> bool {
        let is_for_it = self.pressed_over.get() == Some(found);
        if is_for_it {
            self.pressed_over.set(None);
        }
        is_for_it
    }

    async fn group(&self) -> Result<KeyGroup, Error> {
        let account = self.account();
        self.host.query(ask::Group { account }).await
    }

    async fn runs(&self) -> Result<Stands, Error> {
        loop {
            let group = self.group().await?;
            let ops = match self.next(&group).await? {
                Next::Stands(stands) => return Ok(stands),
                Next::Sends(ops) => ops,
            };
            for op in ops {
                let Err(refusal) = self.host.send(op).await else {
                    continue;
                };
                if self.group().await? == group {
                    return Err(refusal);
                }
                break;
            }
        }
    }

    async fn next(&self, group: &KeyGroup) -> Result<Next, Error> {
        if let Some(next) = self.offers(group).await? {
            return Ok(next);
        }
        let Some(seats) = &group.seats else {
            let read = self.reads(group, false).await?;
            return self.founds(&read, 0).await;
        };
        let (host, held) = (self.host, self.held);
        let (place, stands_at) = (
            self.place(seats.generation),
            as_group(self.account(), seats),
        );
        let is_in = mls_view::follow(host, held, &place, &stands_at).await?;
        let read = self.reads(group, is_in).await?;
        if let Some(waits) = self.waits(seats, is_in).await? {
            let nobody_is_left = !seats.leaves.iter().flatten().any(|leaf| leaf.counts);
            let is_free = nobody_is_left & (waits == Stands::Waits);
            let live = group.newest.filter(|newest| newest.is_live);
            let has_it = live.is_some_and(|live| read.kept.secret(live.version).is_some());
            let waits = match waits {
                Stands::Waits if has_it => Stands::Opens,
                waits => waits,
            };
            return self.starts_or(is_free, &read, seats, waits).await;
        }
        let newest = group
            .newest
            .ok_or_else(|| fault("a group stands and no key does"))?;
        let secret = read.kept.secret(newest.version);
        let lacks_it = newest.is_live & secret.is_none();
        if lacks_it {
            return self.starts_or(false, &read, seats, Stands::Waits).await;
        }
        if let Some(commit) = self.commits(&read, seats).await? {
            return Ok(Next::Sends(vec![commit]));
        }
        let Some(secret) = secret else {
            return Err(fault("a key left, and no commit makes the next version"));
        };
        let mut ops = self.seals(&read, seats, (newest.version, &secret))?;
        ops.extend(self.seals_to_words(newest.version, &secret).await?);
        Ok(match ops.is_empty() {
            true => Next::Stands(Stands::Within),
            false => Next::Sends(ops),
        })
    }

    /// The group started anew, where that is free to be done or was pressed for.
    async fn starts_or(
        &self,
        is_free: bool,
        read: &Read<'_>,
        seats: &Seats,
        waits: Stands,
    ) -> Result<Next, Error> {
        let starts = self.is_pressed_over(waits) | is_free;
        if !starts {
            return Ok(Next::Stands(waits));
        }
        self.founds(read, seats.generation + 1).await
    }

    /// The offer this device still has to make, or that it stays out for another app.
    async fn offers(&self, group: &KeyGroup) -> Result<Option<Next>, Error> {
        let keys = self.held.keys(self.host);
        let own = keys.signature_key().await?;
        let has_offered = keys.cursor(HAS_OFFERED.to_owned()).await? > 0;
        let mut offered = group.devices.iter();
        match offered.find(|offered| offered.device == self.signer) {
            Some(offered) if offered.mls_key == own => {
                if !has_offered {
                    let turn = keys.turn().await?;
                    let marked = keys.read_to(HAS_OFFERED.to_owned(), 1).await;
                    turn.end().await?;
                    marked?;
                }
                if offered.has_one_time {
                    return Ok(None);
                }
            }
            Some(_) if has_offered => {
                let takes_its_place = self.is_pressed_over(Stands::AnotherApp);
                if !takes_its_place {
                    return Ok(Some(Next::Stands(Stands::AnotherApp)));
                }
            }
            _ => {}
        }
        let turn = keys.turn().await?;
        let made = keys.key_packages(KEY_PACKAGES as u32).await;
        turn.end().await?;
        let (key_packages, last_resort) = made?;
        Ok(Some(Next::Sends(vec![Op::Offer {
            last_resort,
            key_packages,
        }])))
    }

    /// Why this device has to wait for another, if it does: its own leaf neither counts nor opens.
    async fn waits(&self, seats: &Seats, is_in: bool) -> Result<Option<Stands>, Error> {
        let own = self.held.keys(self.host).signature_key().await?;
        let leaf = (seats.leaves.iter().flatten()).find(|leaf| leaf.mls_key == own);
        let Some(leaf) = leaf else {
            return Ok(Some(Stands::Waits));
        };
        let is_seated = is_in & leaf.counts & (leaf.device == self.signer);
        Ok((!is_seated).then_some(Stands::SameAppElsewhere))
    }

    /// Reads every row this device can open, and keeps what they give it.
    async fn reads<'a>(&self, group: &'a KeyGroup, is_in: bool) -> Result<Read<'a>, Error> {
        let (host, account) = (self.host, self.account());
        let had = secrets::kept(host, account).await?;
        let mut kept = had.clone();
        let versions = versions(host, account).await?;
        for opened in host.by_words().await? {
            kept.take(opened.version, opened.secret, &versions);
        }
        let ended = kept.read_before..group.seats.as_ref().map_or(0, |seats| seats.generation);
        for generation in ended.clone() {
            for (version, secret) in self.ended(generation).await? {
                kept.take(version, secret, &versions);
            }
        }
        let here = match group.seats.as_ref().filter(|_| is_in) {
            Some(seats) => Some(self.rows_at((seats.generation, seats.epoch)).await?),
            None => None,
        };
        if let Some((rows, key)) = &here {
            let stands_at = group
                .seats
                .as_ref()
                .map(|seats| (seats.generation, seats.epoch));
            for (version, secret) in stands_at.iter().flat_map(|at| self.opens(*at, rows, key)) {
                kept.take(version, secret, &versions);
            }
        }
        kept.go_down(&self.held.chain, account, &versions);
        if kept != had {
            secrets::keep(host, account, &kept).await?;
        }
        if !ended.is_empty() {
            self.forgets(ended.clone()).await?;
            kept.read_before = ended.end;
            secrets::keep(host, account, &kept).await?;
        }
        Ok(Read {
            group,
            versions,
            here,
            kept,
        })
    }

    /// The secrets that lie under an epoch, and the key MLS exports there.
    async fn rows_at(&self, at: (u64, u64)) -> Result<(Vec<SealedSecret>, Secret), Error> {
        let rows = at_epoch(self.host, self.account(), at).await?;
        Ok((rows, self.epoch_key(at.0).await?))
    }

    async fn epoch_key(&self, generation: u64) -> Result<Secret, Error> {
        let keys = self.held.keys(self.host);
        let label = EPOCH_LABEL.to_owned();
        as_key(
            keys.export(self.place(generation), label, KEY as u32)
                .await?,
        )
    }

    fn opens(
        &self,
        (generation, epoch): (u64, u64),
        rows: &[SealedSecret],
        key: &Secret,
    ) -> Vec<(u32, Secret)> {
        let under = Under::Epoch { generation, epoch };
        let opened = rows.iter().filter_map(|row| {
            let secret = self.sealed(row.version).open(key, under, &row.sealed)?;
            Some((row.version, secret))
        });
        opened.collect()
    }

    /// What this device can still open of a group that ended while it was in it: at the epoch it stopped
    /// at, and at each one it still reaches by the commits that came after.
    async fn ended(&self, generation: u64) -> Result<Vec<(u32, Secret)>, Error> {
        let (host, held) = (self.host, self.held);
        let place = self.place(generation);
        let mut opened = Vec::new();
        while let Some(epoch) = held.keys(host).epoch(place.clone()).await? {
            let at = (generation, epoch);
            let (rows, key) = self.rows_at(at).await?;
            opened.extend(self.opens(at, &rows, &key));
            let went_on = Mls::<H>::commits(host, &place, epoch, 1).await?;
            let goes_on = !went_on.is_empty();
            let is_reached = goes_on && mls_view::reach(host, held, &place, epoch + 1).await?;
            if !is_reached {
                break;
            }
        }
        Ok(opened)
    }

    async fn forgets(&self, ended: std::ops::Range<u64>) -> Result<(), Error> {
        let keys = self.held.keys(self.host);
        for generation in ended {
            let place = self.place(generation);
            if keys.epoch(place.clone()).await?.is_none() {
                continue;
            }
            let turn = keys.turn().await?;
            let forgot = keys.forget(place).await;
            turn.end().await?;
            forgot?;
        }
        Ok(())
    }

    /// The version after the newest, whose secret this device draws, sealed under an epoch it makes.
    fn next_key(&self, read: &Read<'_>, at: Under, epoch_key: &Secret) -> Result<NextKey, Error> {
        let newest = read.group.newest.map(|newest| newest.version);
        let version = newest.map_or(1, |newest| newest + 1);
        let secret: Secret = random()?;
        let had = newest.and_then(|newest| Some((newest, read.kept.secret(newest)?)));
        let before = had.map(|(newest, had)| {
            let under = Under::Version(version);
            self.sealed(newest).seal(&earlier(&secret), under, &had)
        });
        Ok(NextKey {
            version,
            scheme: SCHEME.to_owned(),
            public: Opening::of(&secret).sealing_key(),
            sealed: self.sealed(version).seal(epoch_key, at, &secret)?,
            before: before.transpose()?,
        })
    }

    async fn founds(&self, read: &Read<'_>, generation: u64) -> Result<Next, Error> {
        let keys = self.held.keys(self.host);
        let place = self.place(generation);
        let turn = keys.turn().await?;
        let founded = async {
            if keys.epoch(place.clone()).await?.is_none() {
                keys.found(place).await?;
            }
            self.epoch_key(generation).await
        };
        let epoch_key = founded.await;
        turn.end().await?;
        let at = Under::Epoch {
            generation,
            epoch: 0,
        };
        let key = self.next_key(read, at, &epoch_key?)?;
        Ok(Next::Sends(vec![Op::Found { generation, key }]))
    }

    /// The commit that brings in the devices that wait, takes out the leaves that count no more and makes
    /// the next version where a key has left; none where none of the three is there.
    async fn commits(&self, read: &Read<'_>, seats: &Seats) -> Result<Option<Op>, Error> {
        let removes: Vec<u32> = (0u32..)
            .zip(&seats.leaves)
            .filter(|(_, leaf)| matches!(leaf, Some(leaf) if !leaf.counts))
            .map(|(index, _)| index)
            .collect();
        let adds = self.adds(read.group, seats).await?;
        let newest = read.group.newest;
        let live = newest.filter(|newest| newest.is_live);
        let has_nobody_to_move = removes.is_empty() & adds.is_empty();
        if live.is_some() & has_nobody_to_move {
            return Ok(None);
        }
        let keys = self.held.keys(self.host);
        let place = self.place(seats.generation);
        let turn = keys.turn().await?;
        let made = async {
            let packages = adds.into_iter().map(|add| add.key_package).collect();
            let committed = keys.propose(place.clone(), packages, removes).await?;
            let label = EPOCH_LABEL.to_owned();
            let key = keys.export_pending(place, label, KEY as u32).await?;
            Ok::<_, Error>((committed, as_key(key)?))
        };
        let made = made.await;
        turn.end().await?;
        let ((commit, welcome), epoch_key) = made?;
        let at = Under::Epoch {
            generation: seats.generation,
            epoch: seats.epoch + 1,
        };
        let goes_on = live.and_then(|live| Some((live.version, read.kept.secret(live.version)?)));
        let key = match goes_on {
            Some((version, secret)) => Carried::Same {
                sealed: self.sealed(version).seal(&epoch_key, at, &secret)?,
            },
            None => Carried::Next(self.next_key(read, at, &epoch_key)?),
        };
        Ok(Some(Op::Commit {
            commit,
            welcome,
            key,
        }))
    }

    /// The packages of the devices that wait. Two that offer one MLS key can't both be in a group, so
    /// whichever is in it, or comes first, keeps the other out.
    async fn adds(&self, group: &KeyGroup, seats: &Seats) -> Result<Vec<Add>, Error> {
        let stay = || seats.leaves.iter().flatten().filter(|leaf| leaf.counts);
        let mut taken: BTreeSet<[u8; 32]> = stay().map(|leaf| leaf.mls_key).collect();
        let seated: BTreeSet<&[u8]> = stay().map(|leaf| leaf.device.as_slice()).collect();
        let waiting = (group.devices.iter())
            .filter(|offered| !seated.contains(offered.device.as_slice()))
            .filter(|offered| taken.insert(offered.mls_key))
            .map(|offered| offered.device.clone())
            .take(MOST_ASKED);
        let waiting: Vec<Vec<u8>> = waiting.collect();
        match waiting.is_empty() {
            true => Ok(Vec::new()),
            false => Mls::<H>::key_packages(self.host, waiting).await,
        }
    }

    /// The secrets this device has that no row gives to one that joins now, and that it has added no row
    /// for: the newest under this epoch, each older one under the newest.
    fn seals(
        &self,
        read: &Read<'_>,
        seats: &Seats,
        (newest, secret): (u32, &Secret),
    ) -> Result<Vec<Op>, Error> {
        let Some((rows, epoch_key)) = &read.here else {
            return Ok(Vec::new());
        };
        let mut ops = Vec::new();
        let at = (seats.generation, seats.epoch);
        let is_given = self.opens(at, rows, epoch_key).contains(&(newest, *secret));
        let mut brought = rows.iter().filter(|row| row.device == self.signer);
        let has_brought = brought.any(|row| row.version == newest);
        if !(is_given | has_brought) {
            let under = Under::Epoch {
                generation: seats.generation,
                epoch: seats.epoch,
            };
            ops.push(Op::Seal {
                version: newest,
                under,
                sealed: self.sealed(newest).seal(epoch_key, under, secret)?,
            });
        }
        let mut reached = BTreeSet::from([newest]);
        for stands in &read.versions {
            let version = stands.key.version;
            let had = read.kept.secret(version).filter(|_| version != newest);
            let Some(had) = had else {
                continue;
            };
            let sealed = self.sealed(version);
            let by_a_row = stands.under.iter().any(|row| {
                let later = read.kept.secret(row.later);
                let later = later.filter(|_| reached.contains(&row.later));
                let under = Under::Version(row.later);
                later.and_then(|later| sealed.open(&earlier(&later), under, &row.sealed))
                    == Some(had)
            });
            reached.insert(version);
            let mut brought = stands.under.iter().filter(|row| row.device == self.signer);
            let has_brought = brought.any(|row| row.later == newest);
            if by_a_row | has_brought {
                continue;
            }
            let under = Under::Version(newest);
            ops.push(Op::Seal {
                version,
                under,
                sealed: sealed.seal(&earlier(secret), under, &had)?,
            });
        }
        Ok(ops)
    }

    /// The newest secret for each of the account's recovery words that has no copy of this device's.
    async fn seals_to_words(&self, version: u32, secret: &Secret) -> Result<Vec<Op>, Error> {
        let (host, account) = (self.host, self.account());
        let mut waiting = words_to_seal(host, account, self.signer).await?;
        waiting.retain(|words| words.scheme == recovery::SCHEME);
        if waiting.is_empty() {
            return Ok(Vec::new());
        }
        let for_words = ForWords {
            secret: *secret,
            computers: host.computers().await?,
        };
        let plain = encode(&for_words);
        let bound_to = words_bound_to(&self.held.chain, account, version);
        let mut ops = Vec::new();
        for WaitingWords {
            words, sealing_key, ..
        } in waiting
        {
            match hybrid::seal(&sealing_key, &plain, &bound_to, random()?) {
                Ok(sealed) => ops.push(Op::SealToWords {
                    words,
                    version,
                    sealed,
                }),
                Err(refused) => host.log(&format!(
                    "recovery: one of this account's words takes no copy: {refused:?}"
                )),
            }
        }
        Ok(ops)
    }
}
