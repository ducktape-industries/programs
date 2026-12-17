//! A program opts individual fields into its account store. On an older host, keep using the
//! original local keys. Changes made while opening belong to that opening alone.
use std::collections::BTreeMap;
use std::future::Future;

use borsh::{BorshDeserialize, BorshSerialize};

use super::{Error, Store, malformed, methods};
use methods::{
    PersonalCall, PersonalField, PersonalName, PersonalType, StorePersonal, StoreScan, StoreSet,
};

pub fn field(key: &str, value: PersonalType) -> PersonalField {
    PersonalField {
        name: PersonalName::Key(key.into()),
        value,
    }
}

pub fn children(prefix: &str, value: PersonalType) -> PersonalField {
    PersonalField {
        name: PersonalName::Children(prefix.into()),
        value,
    }
}

pub type Fields = BTreeMap<String, Vec<u8>>;
pub type Edits = BTreeMap<String, Option<Vec<u8>>>;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sharing {
    #[default]
    Opening,
    Local,
    Personal,
}

#[derive(Default)]
pub struct Preferences {
    mode: Sharing,
    revision: u64,
    pending: Edits,
    local: Edits,
}

impl Preferences {
    pub fn start(&mut self) -> u64 {
        self.mode = Sharing::Opening;
        self.pending.clear();
        self.local.clear();
        self.changed()
    }

    pub fn changed(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    pub fn current(&self, revision: u64) -> bool {
        self.revision == revision
    }

    pub fn mode(&self) -> Sharing {
        self.mode
    }

    pub fn opened(&mut self, store: &Store, mode: Sharing) {
        self.mode = mode;
        let pending = std::mem::take(&mut self.pending);
        let local = std::mem::take(&mut self.local);
        self.save(store, pending, local);
    }

    pub fn set(&mut self, store: &Store, key: &str, value: &impl BorshSerialize) {
        let edits = BTreeMap::from([(key.to_owned(), Some(methods::encode(value)))]);
        self.save(store, edits.clone(), edits);
    }

    pub fn save(&mut self, store: &Store, shared: Edits, local: Edits) {
        match self.mode {
            Sharing::Opening => {
                self.pending.extend(shared);
                self.local.extend(local);
            }
            Sharing::Local => {
                for edit in local {
                    store.0.notify::<StoreSet>(edit);
                }
            }
            Sharing::Personal if !shared.is_empty() => {
                store
                    .0
                    .notify::<StorePersonal>(PersonalCall::Edit(shared.into_iter().collect()));
            }
            Sharing::Personal => {}
        }
    }
}

impl Store {
    pub fn personal(
        &self,
        fields: Vec<PersonalField>,
    ) -> impl Future<Output = Result<Sharing, Error>> + 'static + use<> {
        let opening = self.0.ask::<StorePersonal>(PersonalCall::Open(fields));
        async move {
            match opening.await {
                Ok(()) => Ok(Sharing::Personal),
                Err(error) if error.code == methods::refusal::UNKNOWN_REQUEST => Ok(Sharing::Local),
                Err(error) => Err(error),
            }
        }
    }

    pub fn import(
        &self,
        fields: Fields,
    ) -> impl Future<Output = Result<(), Error>> + 'static + use<> {
        let sent = (!fields.is_empty()).then(|| {
            self.0
                .ask::<StorePersonal>(PersonalCall::Import(fields.into_iter().collect()))
        });
        async move {
            match sent {
                Some(sent) => sent.await,
                None => Ok(()),
            }
        }
    }

    pub async fn scan<T: BorshDeserialize>(
        &self,
        prefix: &str,
    ) -> Result<BTreeMap<String, T>, Error> {
        let mut values = BTreeMap::new();
        let mut after = None;
        loop {
            let request = (prefix.to_owned(), after, ::store::LISTED);
            let (page, next) = self.0.ask::<StoreScan>(request).await?;
            for (key, bytes) in page {
                values.insert(key, methods::decode(&bytes).map_err(malformed)?);
            }
            let Some(key) = next else { return Ok(values) };
            after = Some(key);
        }
    }
}
