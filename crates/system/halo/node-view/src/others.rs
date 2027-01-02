//! Every computer halo lists, a page at a time, of which the list shows those that stand nowhere else in
//! it, and what is read of the computer whose page is shown, whoever it belongs to (README).
use futures::future::try_join_all;
use halo_contract::ask;
use identity_role::{Kind, Standing};
use view::Paged;
use view::accounts::{Holder, Principal};
use view::prelude::*;

use crate::hosting::Seen;
use crate::queries::Listed;
use crate::{Nodes, is_answered, words};

const PAGE: u32 = 30;

#[derive(Default)]
pub(crate) struct Others {
    pub(crate) listing: Option<Paged<Other, Nodes>>,
    shown: Option<Vec<u8>>,
    seen: Reread<Seen>,
}

/// A computer as halo's list comes upon it: by that key first, then by its other one where halo lists
/// both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Other {
    pub(crate) keys: Vec<Listed>,
}

impl Other {
    pub(crate) fn key(&self) -> &[u8] {
        &self.keys[0].key
    }

    pub(crate) fn is(&self, key: &[u8]) -> bool {
        self.keys.iter().any(|one| one.key == key)
    }

    fn is_the_second_time(&self) -> bool {
        self.keys.iter().any(|one| one.key.as_slice() < self.key())
    }
}

async fn page(host: Host, after: Option<Vec<u8>>) -> Result<(Vec<Other>, Option<Vec<u8>>), Error> {
    let limit = Some(PAGE);
    let (_, nodes, next) = host.query(ask::Nodes { after, limit }).await?;
    let others = nodes.into_iter().map(|node| other(&host, node));
    Ok((try_join_all(others).await?, next))
}

async fn other(host: &Host, node: halo_contract::Node) -> Result<Other, Error> {
    let beside = crate::hosting::listed_beside(host, &node.key).await?;
    let keys = [node].into_iter().chain(beside);
    Ok(Other {
        keys: keys.map(Listed::from).collect(),
    })
}

impl Nodes {
    pub(crate) fn list_the_others(&mut self, cx: &mut Context<Self>) {
        let read = |reading: &Reading, after| page(reading.host(), after);
        let listing = Paged::new(read, |view: &mut Nodes| view.others.listing.as_mut(), cx);
        self.others.listing = Some(listing);
    }

    pub(crate) fn more_others(&mut self, cx: &mut Context<Self>) {
        if let Some(listing) = &mut self.others.listing {
            listing.more(cx);
        }
    }

    pub(crate) fn listed_nowhere_else(&self) -> Vec<&Other> {
        let listing = self.others.listing.as_ref();
        let listed = listing.map_or(&[][..], Paged::rows).iter();
        let is_one = |other: &&Other| {
            let stands = other.is_the_second_time() | self.belongs_to_the_reader(&other.keys);
            !(stands | self.member(other.key()).is_some())
        };
        listed.filter(is_one).collect()
    }

    /// It stands under Your computers, whatever else it is.
    pub(crate) fn belongs_to_the_reader(&self, keys: &[Listed]) -> bool {
        let reader = self.reader.account;
        reader.is_some_and(|reader| keys.iter().any(|one| one.is_of(reader)))
    }

    pub(crate) fn look_at_the_one_shown(&mut self, cx: &mut Context<Self>) {
        let shown = self.computer_shown(cx);
        let shown = shown.filter(|key| self.owned().is_none_or(|read| read.own(key).is_none()));
        let shown = shown.map(<[u8]>::to_vec);
        if shown == self.others.shown {
            return;
        }
        self.others.shown = shown;
        self.others.seen = Reread::default();
        self.read_the_one_shown(cx);
    }

    pub(crate) fn read_the_one_shown(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.others.shown.clone() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.others.seen,
            move |_, reading| crate::hosting::seen(reading.host(), key.clone()),
            Self::read_the_one_shown,
            Self::pane_moved,
        );
    }

    pub(crate) fn seen(&self, key: &[u8]) -> Option<&Loadable<Seen>> {
        let is_shown = self.others.shown.as_deref() == Some(key);
        is_shown.then_some(&*self.others.seen)
    }

    /// Whether what the computer shown runs is still being read.
    pub(crate) fn reads_what_it_runs(&self, key: &[u8]) -> bool {
        !self.seen(key).is_some_and(is_answered)
    }

    /// The keys of a computer as halo lists them; none of it while they are not read.
    pub(crate) fn keys_of(&self, key: &[u8]) -> Option<Vec<Listed>> {
        if let Some(member) = self.member(key) {
            return Some(member.listed.clone());
        }
        let keys = &self.seen(key)?.ready()?.keys;
        Some(keys.iter().cloned().map(Listed::from).collect())
    }

    /// Whether a computer is the reader's or asks to be, once one of the reads that say so is in.
    pub(crate) fn is_the_readers(&self, key: &[u8]) -> Option<bool> {
        if self.reader.account.is_none() {
            return Some(false);
        }
        if let Some(read) = self.owned() {
            return Some(read.own(key).is_some());
        }
        let keys = self.keys_of(key)?;
        Some(self.belongs_to_the_reader(&keys))
    }

    /// Who answers for a computer: its owner in halo, and where it has none, or one that is the computer
    /// itself or a program of the network, whoever manages the account `key` is on. None where nobody
    /// answers for that account.
    pub(crate) fn who_operates(&self, key: &[u8], listed: &[Listed]) -> Option<Holder> {
        let names = self.accounts.names();
        for one in listed {
            let Some(owner) = one.owner else {
                continue;
            };
            let holder = names.holder(&one.key);
            let face = names.face(&Principal::Account(owner));
            let (Holder::Account(_) | Holder::Nobody, Some(face)) = (holder, face) else {
                return Some(Holder::Coming);
            };
            let is_its_own = holder == Holder::Account(owner);
            let is_a_program = matches!(face.kind(), Some(Kind::System(_)));
            if !(is_its_own | is_a_program) {
                return Some(Holder::Account(owner));
            }
        }
        let Holder::Account(holder) = names.holder(key) else {
            return Some(names.holder(key));
        };
        let Some(face) = names.face(&Principal::Account(holder)) else {
            return Some(Holder::Coming);
        };
        match face.kind()? {
            Kind::User => Some(Holder::Account(holder)),
            Kind::Program {
                manager,
                standing: Standing::Active | Standing::Suspended,
                ..
            } => Some(Holder::Account(manager)),
            Kind::Program { .. } | Kind::System(_) | Kind::Foreign { .. } => None,
        }
    }

    /// Whether no person and no agent acts from an account: it is a program's of the network, or the
    /// computer's own, which one of its keys is on and no script answers for.
    pub(crate) fn is_nobodys(&self, account: u64, keys: &[Listed]) -> bool {
        let names = self.accounts.names();
        let Some(face) = names.face(&Principal::Account(account)) else {
            return false;
        };
        let holds = |one: &Listed| names.holder(&one.key) == Holder::Account(account);
        match face.kind() {
            Some(Kind::System(_)) => true,
            Some(Kind::Program { script: None, .. }) => keys.iter().any(holds),
            Some(Kind::User | Kind::Program { .. } | Kind::Foreign { .. }) | None => false,
        }
    }

    /// Whose a computer is, in words; none of them until it is read.
    pub(crate) fn whose(&self, keys: &[Listed]) -> String {
        let Some(first) = keys.first() else {
            return String::new();
        };
        let names = self.accounts.names();
        let named = |account| names.member(&Principal::Account(account));
        match self.who_operates(&first.key, keys) {
            Some(Holder::Coming) => {
                let refused = self.accounts.refused();
                refused.map(words::operator_unread).unwrap_or_default()
            }
            Some(Holder::Account(operator)) => match named(operator) {
                unread if unread.is_empty() => unread,
                operator => words::operated_by(&operator, None),
            },
            Some(Holder::Nobody) | None => match keys.iter().find_map(|one| one.asks) {
                Some(asks) => match named(asks) {
                    unread if unread.is_empty() => unread,
                    name => say!(asks_to_be_names, name),
                },
                None => say!(nobodys_yet).to_owned(),
            },
        }
    }

    /// What the account one of the keys is on is called.
    pub(crate) fn called(&self, keys: &[Listed]) -> Option<String> {
        let names = self.accounts.names();
        let named = |one: &Listed| match names.holder(&one.key) {
            Holder::Account(holder) => Some(names.member(&Principal::Account(holder))),
            Holder::Coming | Holder::Nobody => None,
        };
        keys.iter().filter_map(named).find(|name| !name.is_empty())
    }
}
