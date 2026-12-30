//! What is known of an account, and how the accounts a question means are named to whoever fills the role.
use abi::open::Open;
use abi::{AccountNumber, BlobId, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Ownership;
use store::{Page, PageRows};

use crate::{Account, Kind, LinkId, Nature, Profile, Shown, Sort, Standing, Status};

/// What is known of an account, one that ended too. It crosses in an [`Open`], so it may gain fields
/// at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Known {
    pub number: AccountNumber,
    pub name: String,
    /// The picture to show: its own, else the one the network lends it.
    pub avatar: Option<BlobId>,
    /// The picture for each look it has one for.
    pub looks: Vec<Open<Shown>>,
    pub bio: Option<String>,
    pub status: Option<Status>,
    pub kind: Open<Kind>,
    /// None for a linked network's user before their network's first card.
    pub nature: Option<Open<Nature>>,
    pub standing: Standing,
    /// Whom a program account answers beside its manager. None for any other account.
    pub answers: Option<Ownership>,
    /// What this network calls the network a linked one's account is of.
    pub home: Option<String>,
    /// How many keys act as it.
    pub keys: u32,
    /// How many keys it had and has no more.
    pub departures: u64,
}

impl Known {
    pub fn kind(&self) -> Option<Kind> {
        self.kind.read()
    }

    pub fn nature(&self) -> Option<Nature> {
        self.nature.as_ref()?.read()
    }

    pub fn revoked(&self) -> bool {
        self.standing == Standing::Revoked
    }

    /// Whether whoever looks for somebody by name may mean it, which nobody does by a program, a
    /// resource or a computer, on whichever network it is.
    pub fn is_somebody(&self) -> bool {
        let sort = self.kind().as_ref().map(Sort::of);
        match sort {
            Some(Sort::Person | Sort::Agent) => true,
            Some(Sort::Linked) => !matches!(
                self.nature(),
                Some(Nature::Program | Nature::Node { .. } | Nature::Resource { .. })
            ),
            Some(Sort::Program | Sort::Computer) | None => false,
        }
    }

    /// The account's name as every reader says it: nobody of a linked network goes by a name that
    /// somebody of this one could have, so theirs comes after their network's.
    pub fn called(&self) -> String {
        match self.network() {
            Some(network) => format!("{network}/{}", self.name),
            None => self.name.clone(),
        }
    }

    /// What the network a linked one's account is of is called here, or its link's number where nobody
    /// here gave it a name.
    pub fn network(&self) -> Option<String> {
        let Some(Kind::Foreign { link, .. }) = self.kind() else {
            return None;
        };
        Some(self.home.clone().unwrap_or_else(|| format!("link {link}")))
    }

    /// What an account's own record says of it: no looks, no status, no picture lent.
    pub fn of(account: &Account) -> Known {
        let standing = match account.revoked() {
            true => Standing::Revoked,
            false => account.kind().standing(),
        };
        Known {
            avatar: account.card.avatar,
            bio: account.card.bio.clone(),
            standing,
            keys: account.keys().len() as u32,
            ..Known::from(account.profile())
        }
    }
}

impl From<Profile> for Known {
    fn from(profile: Profile) -> Known {
        let kind = &profile.kind;
        Known {
            number: profile.number,
            name: profile.name,
            avatar: None,
            looks: Vec::new(),
            bio: None,
            status: None,
            kind: Open::of(kind),
            nature: kind.nature().as_ref().map(Open::of),
            standing: kind.standing(),
            answers: matches!(kind, Kind::Program { .. }).then_some(Ownership::Anyone),
            home: None,
            keys: 0,
            departures: 0,
        }
    }
}

/// How an account is named to whoever asks about it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reference {
    Account(AccountNumber),
    /// A key that acts as it.
    Key(Vec<u8>),
    /// Its whole name, which one account alone goes by.
    Name(String),
    /// The program whose own account it is.
    Program(ProgramId),
    /// A linked network's user, by their number there.
    Linked {
        link: LinkId,
        account: AccountNumber,
    },
}

/// Which accounts a list is of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// Everyone, by number, those that ended too.
    Every = 0,
    /// Those of one sort that didn't end, by number.
    Of(Sort) = 1,
    /// Those a word of whose name starts so and that didn't end: programs, resources and computers among
    /// them only where `programs` says so.
    Named { starts: String, programs: bool } = 2,
    /// The program accounts an account manages.
    ManagedBy(AccountNumber) = 3,
    /// The program accounts a program runs.
    RunBy(ProgramId) = 4,
    /// The users of a linked network who came over, all or those of one name.
    Linked { link: LinkId, name: Option<String> } = 5,
    /// Whom an account blocks.
    BlockedBy(AccountNumber) = 6,
}

/// A page of accounts, and how many there are in all where that is counted.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KnownPage {
    pub accounts: PageRows<Open<Known>>,
    pub all: Option<u64>,
}

impl Page for KnownPage {
    type Row = Open<Known>;
    fn into_parts(self) -> (Vec<Open<Known>>, Option<Vec<u8>>) {
        self.accounts.into_parts()
    }
}

/// Why somebody takes nothing from another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Refusal {
    /// They block that one.
    Blocked = 0,
    /// They are an agent that answers others and not that one.
    Unanswered = 1,
}
