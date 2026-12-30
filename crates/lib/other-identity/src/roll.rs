//! The one list: every account ever made, with each key it ever had and the height that one left at.
use std::collections::BTreeMap;

use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{
    Account, Card, Category, Control, Crossing, FOREIGN, Key, Life, LinkId, Ownership, Script,
    Shown, Standing, Status,
};
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx, not_found};
use store::Item;

const ROLL: Item<Vec<Entry>> = Item::new("roll");

pub(crate) const TABLES: &[Table] = &[ROLL.table()];

/// What an account is.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Is {
    Person,
    Agent {
        manager: AccountNumber,
        /// Whether that manager took it on, and so lets it act for them.
        is_taken_on: bool,
        category: Category,
        script: Option<Script>,
    },
    Program(ProgramId),
    Linked {
        link: LinkId,
        account: AccountNumber,
        card: Open<Crossing>,
    },
}

/// A key an account has or had.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Held {
    pub key: Key,
    pub only_reads: bool,
    pub until: Option<u64>,
}

/// Why an account does not act.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub(crate) enum Stop {
    /// Its manager's pause, or its own.
    Paused,
    /// The network's, which stops every account under it too.
    Barred,
    Ended,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Entry {
    pub number: AccountNumber,
    pub is: Is,
    pub card: Card,
    pub status: Option<Status>,
    pub looks: Vec<Shown>,
    pub keys: Vec<Held>,
    pub answers: Ownership,
    pub blocks: Vec<AccountNumber>,
    /// Each at the height it began.
    pub stops: BTreeMap<Stop, u64>,
}

impl Entry {
    pub fn manager(&self) -> Option<AccountNumber> {
        match self.is {
            Is::Agent { manager, .. } => Some(manager),
            Is::Person | Is::Program(_) | Is::Linked { .. } => None,
        }
    }

    pub fn has_ended(&self) -> bool {
        self.stops.contains_key(&Stop::Ended)
    }

    fn held(&self, only_reads: bool) -> impl Iterator<Item = &Key> {
        let held = self.keys.iter().filter(|held| held.until.is_none());
        held.filter(move |held| held.only_reads == only_reads)
            .map(|held| &held.key)
    }

    pub fn signs(&self) -> impl Iterator<Item = &Key> {
        self.held(false)
    }

    pub fn reads(&self) -> impl Iterator<Item = &Key> {
        self.held(true)
    }

    /// How often a key signed for it, whether that one still does or not.
    pub fn joined(&self, key: &[u8]) -> impl Iterator<Item = &Held> {
        let signed = self.keys.iter().filter(|held| !held.only_reads);
        signed.filter(move |held| held.key.key == key)
    }

    /// How many keys went.
    pub fn leaves(&mut self, height: u64, goes: impl Fn(&Held) -> bool) -> usize {
        let held = self.keys.iter_mut().filter(|held| held.until.is_none());
        let mut gone = 0;
        for held in held {
            if goes(held) {
                held.until = Some(height);
                gone += 1;
            }
        }
        gone
    }
}

pub(crate) struct Accounts(pub Vec<Entry>);

impl Accounts {
    pub fn read(ctx: &QueryCtx) -> Result<Accounts, Error> {
        Ok(Accounts(ROLL.get(ctx)?.unwrap_or_default()))
    }

    pub fn write(&self, ctx: &ExecCtx) {
        ROLL.put(ctx, &self.0);
    }

    pub fn get(&self, number: AccountNumber) -> Option<&Entry> {
        self.0.iter().find(|entry| entry.number == number)
    }

    pub fn entry(&self, number: AccountNumber) -> Result<&Entry, Error> {
        self.get(number).ok_or_else(|| nobody(number))
    }

    pub fn change(&mut self, number: AccountNumber) -> Result<&mut Entry, Error> {
        let mut entries = self.0.iter_mut();
        let entry = entries.find(|entry| entry.number == number);
        entry.ok_or_else(|| nobody(number))
    }

    /// The account a key signs for, acting or not.
    pub fn signing(&self, key: &[u8]) -> Option<&Entry> {
        let has = |entry: &&Entry| entry.signs().any(|held| held.key == key);
        self.0.iter().find(has)
    }

    pub fn reading(&self, key: &[u8]) -> Option<&Entry> {
        let has = |entry: &&Entry| entry.reads().any(|held| held.key == key);
        self.0.iter().find(has)
    }

    pub fn program(&self, id: &str) -> Option<&Entry> {
        let is = |entry: &&Entry| matches!(&entry.is, Is::Program(program) if program == id);
        self.0.iter().find(is)
    }

    pub fn linked(&self, from: LinkId, theirs: AccountNumber) -> Option<&Entry> {
        let is = |entry: &&Entry| matches!(entry.is, Is::Linked { link, account, .. } if (link, account) == (from, theirs));
        self.0.iter().find(is)
    }

    pub fn add(&mut self, ctx: &ExecCtx, name: String, is: Is) -> &mut Entry {
        let is_linked = matches!(is, Is::Linked { .. });
        let alike = (self.0.iter()).filter(|entry| (entry.number >= FOREIGN) == is_linked);
        let next = alike.count() as u64 + 1;
        let number = match is_linked {
            true => FOREIGN | next,
            false => next,
        };
        self.0.push(Entry {
            number,
            is,
            card: Card {
                name,
                avatar: None,
                bio: None,
                updated_at: ctx.env().time,
            },
            status: None,
            looks: Vec::new(),
            keys: Vec::new(),
            answers: Ownership::Anyone,
            blocks: Vec::new(),
            stops: BTreeMap::new(),
        });
        let added = self.0.len() - 1;
        &mut self.0[added]
    }

    /// An account and whoever is above it, the nearest first.
    pub fn up_from(&self, number: AccountNumber) -> Vec<&Entry> {
        let mut up: Vec<&Entry> = Vec::new();
        let mut next = self.get(number);
        while let Some(entry) = next {
            if up.iter().any(|seen| seen.number == entry.number) {
                break;
            }
            up.push(entry);
            next = entry.manager().and_then(|manager| self.get(manager));
        }
        up
    }

    /// The height an account stopped acting at, by a stop of its own or a bar on whoever is above it.
    pub fn stopped_at(&self, number: AccountNumber) -> Option<u64> {
        let up = self.up_from(number).into_iter();
        let stops = up.flat_map(|entry| entry.stops.iter().map(move |stop| (entry.number, stop)));
        let its = stops.filter(|(at, (stop, _))| *at == number || **stop == Stop::Barred);
        its.map(|(_, (_, height))| *height).min()
    }

    pub fn standing(&self, number: AccountNumber) -> Standing {
        let has_ended = self.get(number).is_some_and(Entry::has_ended);
        match (has_ended, self.stopped_at(number)) {
            (true, _) => Standing::Revoked,
            (false, Some(_)) => Standing::Suspended,
            (false, None) => Standing::Active,
        }
    }

    pub fn acts(&self, number: AccountNumber) -> bool {
        self.standing(number) == Standing::Active
    }

    /// The account as the role tells of one.
    pub fn told(&self, entry: &Entry) -> Account {
        let keys: Vec<Key> = entry.signs().cloned().collect();
        let control = match entry.is.clone() {
            Is::Person => Control::User { keys },
            Is::Program(program) => Control::System { program },
            Is::Linked { link, account, .. } => Control::Foreign { link, account },
            Is::Agent {
                manager,
                category,
                script,
                ..
            } => Control::Program {
                manager,
                category,
                script,
                life: match self.standing(entry.number) {
                    Standing::Active => Life::Active { keys },
                    Standing::Suspended => Life::Suspended { keys },
                    Standing::Revoked => Life::Revoked,
                },
            },
        };
        Account {
            number: entry.number,
            card: entry.card.clone(),
            control,
        }
    }
}

fn nobody(number: AccountNumber) -> Error {
    not_found(format!(
        "there is no account {number}: Find finds one by its name"
    ))
}
