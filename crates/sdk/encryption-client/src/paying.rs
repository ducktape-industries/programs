//! What this account's devices owe the others who open the same things: a thing's next key, copies of the
//! newest, and the keys of versions that later ones lack. Each is done by itself, so one that fails keeps
//! no other waiting and stays owed.
use std::collections::BTreeSet;

use encryption_contract::{
    COPIES_IN_AN_OP, CopyState, KeyCopy, Op, Opener as Opening, Owed, Public, SCHEME, Work, ask,
};
use error::Error;
use mls_contract::{AccountKey, AccountNumber, MOST_ASKED};
use thing_keys::{KEY, NONCE, RANDOM, Reader, ThingKey};

use crate::{Bound, Client, Opener, PAGE, PageRequest, refused};

/// An account, and the key it has now.
type Sealing = (AccountNumber, AccountKey);

impl<C: Client> Opener<C> {
    pub async fn pay(&self, me: AccountNumber) -> Result<Vec<Error>, Error> {
        let mut owed = self.every(|page| ask::Owed { page }).await?;
        if owed.is_empty() {
            return Ok(Vec::new());
        }
        let from = u32::from_le_bytes(self.drawn().await?) as usize % owed.len();
        owed.rotate_left(from);
        let mut unpaid = Vec::new();
        for owed in owed {
            if let Err(refused) = self.pay_one(me, &owed).await {
                let thing = &owed.thing;
                self.client.log(&format!(
                    "encryption: {:?} is still owed to {}/{}/{}: {refused}",
                    owed.work, thing.program, thing.kind, thing.id
                ));
                unpaid.push(refused);
            }
        }
        Ok(unpaid)
    }

    async fn pay_one(&self, me: AccountNumber, owed: &Owed) -> Result<(), Error> {
        let of = Bound {
            thing: owed.thing.clone(),
            bound_to: owed.bound_to.to_string(),
        };
        match (&owed.work, owed.newest) {
            (Work::NewKey { takes_back }, newest) => {
                self.next_key(me, &of, (newest, *takes_back)).await
            }
            (Work::Copies, Some(newest)) => self.copies(&of, newest).await,
            (Work::Backs { versions }, Some(_)) => self.backs(&of, versions).await,
            (Work::Copies | Work::Backs { .. }, None) => Ok(()),
        }
    }

    async fn openers(&self, of: &Bound) -> Result<Vec<Opening>, Error> {
        let mut openers = Vec::new();
        let mut page = PageRequest::first(PAGE);
        loop {
            let thing = of.thing.clone();
            let read = self.client.query(ask::Openers { thing, page }).await?;
            let Some(read) = read else {
                return Ok(openers);
            };
            openers.extend(read.items);
            if read.next.is_none() {
                return Ok(openers);
            }
            page = PageRequest::resume(read.next, PAGE);
        }
    }

    async fn sealing_to(&self, accounts: &[AccountNumber]) -> Result<Vec<Sealing>, Error> {
        let mut to = Vec::new();
        for accounts in accounts.chunks(MOST_ASKED) {
            let asked = mls_contract::ask::Keys {
                accounts: accounts.to_vec(),
            };
            let keys = self.client.query(asked).await?;
            let live = accounts.iter().copied().zip(keys);
            to.extend(live.filter_map(|(account, key)| {
                Some((account, key.filter(|key| key.scheme == SCHEME)?))
            }));
        }
        Ok(to)
    }

    async fn copied(
        &self,
        of: &Bound,
        (version, key): (u32, &ThingKey),
        to: impl IntoIterator<Item = &Sealing>,
    ) -> Result<Vec<KeyCopy>, Error> {
        let at = of.at(&self.network, version);
        let mut copies = Vec::new();
        for (account, sealing) in to {
            let reader = Reader {
                account: *account,
                under: sealing.version,
                public: &sealing.public,
            };
            match key.copy(&at, &reader, self.drawn::<RANDOM>().await?) {
                Ok(sealed) => copies.push(KeyCopy {
                    account: *account,
                    under: sealing.version,
                    sealed,
                }),
                Err(refused) => self.client.log(&format!(
                    "encryption: account {account}'s key takes nothing: {refused:?}"
                )),
            }
        }
        Ok(copies)
    }

    async fn hands(&self, of: &Bound, version: u32, copies: &[KeyCopy]) -> Result<(), Error> {
        for copies in copies.chunks(COPIES_IN_AN_OP) {
            let brought = Op::Copies {
                thing: of.thing.clone(),
                version,
                copies: copies.to_vec(),
                back: None,
            };
            self.client.send(brought).await?;
        }
        Ok(())
    }

    async fn next_key(
        &self,
        me: AccountNumber,
        of: &Bound,
        (over, takes_back): (Option<u32>, bool),
    ) -> Result<(), Error> {
        let openers: BTreeSet<AccountNumber> = (self.openers(of).await?.into_iter())
            .map(|opener| opener.account)
            .filter(|account| *account != me)
            .collect();
        let mine = self.sealing_to(&[me]).await?;
        if mine.is_empty() {
            return Ok(());
        }
        let others: Vec<AccountNumber> = openers.into_iter().collect();
        let others = self.sealing_to(&others).await?;
        let version = over.map_or(1, |over| over + 1);
        let next = ThingKey::new(self.drawn::<KEY>().await?);
        let back = match over.filter(|_| takes_back) {
            Some(over) => self.back(of, (version, &next), over).await?,
            None => None,
        };
        let to = mine.iter().chain(&others);
        let copies = self.copied(of, (version, &next), to).await?;
        let (first, later) = copies.split_at(copies.len().min(COPIES_IN_AN_OP));
        let made = Op::NewKey {
            thing: of.thing.clone(),
            over,
            public: Public {
                scheme: SCHEME.to_owned(),
                key: next.public(),
            },
            copies: first.to_vec(),
            back,
        };
        self.client.send(made).await?;
        self.holds(of, version, &next);
        self.hands(of, version, later).await
    }

    async fn back(
        &self,
        of: &Bound,
        (version, key): (u32, &ThingKey),
        before: u32,
    ) -> Result<Option<Vec<u8>>, Error> {
        let Ok(before) = self.reach(of, before).await? else {
            return Ok(None);
        };
        let at = of.at(&self.network, version);
        let sealed = key.back(&at, &before, self.drawn::<NONCE>().await?);
        sealed.map(Some).map_err(refused)
    }

    async fn copies(&self, of: &Bound, newest: u32) -> Result<(), Error> {
        let Ok(key) = self.reach(of, newest).await? else {
            return Ok(());
        };
        let is_without = |state| matches!(state, CopyState::NoCopy | CopyState::UnderEarlierKey);
        let without: Vec<AccountNumber> = (self.openers(of).await?.into_iter())
            .filter(|opener| is_without(opener.state))
            .map(|opener| opener.account)
            .collect();
        let to = self.sealing_to(&without).await?;
        let copies = self.copied(of, (newest, &key), &to).await?;
        self.hands(of, newest, &copies).await
    }

    async fn backs(&self, of: &Bound, lacking: &[u32]) -> Result<(), Error> {
        let versions = self.versions(of, 1).await?;
        for version in lacking {
            let above = self.reach_among(of, *version, &versions).await?;
            let before = self.reach_among(of, version - 1, &versions).await?;
            let (Ok(above), Ok(before)) = (above, before) else {
                continue;
            };
            let at = of.at(&self.network, *version);
            let back = above.back(&at, &before, self.drawn::<NONCE>().await?);
            let brought = Op::Copies {
                thing: of.thing.clone(),
                version: *version,
                copies: Vec::new(),
                back: Some(back.map_err(refused)?),
            };
            self.client.send(brought).await?;
        }
        Ok(())
    }
}
