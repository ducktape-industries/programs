//! What an account is: who acts as it, what it shows of itself, how it stands.
use abi::{AccountNumber, BlobId, ProgramId, Scheme};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Party;

use crate::LinkId;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    User,
    Program {
        manager: AccountNumber,
        category: Category,
        standing: Standing,
        script: Option<Script>,
    },
    System(ProgramId),
    Foreign {
        link: LinkId,
        account: AccountNumber,
    },
}

impl Kind {
    /// What an account of this kind is; none for a linked network's user, whose card says it, and for a
    /// program account of a category this reader does not know.
    pub fn nature(&self) -> Option<Nature> {
        let (category, standing) = match self {
            Kind::User => return Some(Nature::Person),
            Kind::System(_) => return Some(Nature::Program),
            Kind::Foreign { .. } => return None,
            Kind::Program {
                category, standing, ..
            } => (category, *standing),
        };
        match category {
            Category::Agent => Some(Nature::Agent { standing }),
            Category::Resource => Some(Nature::Resource { standing }),
            Category::Computer => Some(Nature::Node { standing }),
            Category::Other(_) => None,
        }
    }

    pub fn standing(&self) -> Standing {
        match self {
            Kind::Program { standing, .. } => *standing,
            Kind::User | Kind::System(_) | Kind::Foreign { .. } => Standing::Active,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Script {
    pub calls: ProgramId,
    pub config: String,
}

abi::words! {
    /// What a program account is for.
    pub enum Category {
        /// It speaks and works as itself.
        Agent = 0,
        /// It is a resource's: the program that keeps the resource acts as it.
        Resource = 1,
        /// It is a computer's of this network, which acts as it with its own key.
        Computer = 2,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Active,
    Suspended,
    Revoked,
}

/// What an account is, told to whoever meets it on its own network or another. It may gain kinds,
/// so it stands in an [`Open`](abi::open::Open), which a reader without the kind still carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Nature {
    /// A person holding their own keys.
    Person,
    /// An agent, a program account, with its standing.
    Agent { standing: Standing },
    /// A program's own account.
    Program,
    /// A computer's account, with its standing.
    Node { standing: Standing },
    /// The account of a resource a program keeps, with its standing.
    Resource { standing: Standing },
}

impl Nature {
    /// Whether an account of this nature has devices that share keys among them.
    pub fn has_devices(&self) -> bool {
        matches!(self, Self::Person | Self::Agent { .. })
    }
}

/// What a list of a network's accounts sorts them into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Sort {
    Person,
    Agent,
    /// A program's own account, and a program account that is neither an agent nor a computer's.
    Program,
    /// A linked network's user.
    Linked,
    /// A computer's account.
    Computer,
}

impl Sort {
    pub const ALL: [Sort; 5] = [
        Sort::Person,
        Sort::Agent,
        Sort::Program,
        Sort::Linked,
        Sort::Computer,
    ];

    pub fn of(kind: &Kind) -> Sort {
        match kind {
            Kind::User => Sort::Person,
            Kind::Program {
                category: Category::Agent,
                ..
            } => Sort::Agent,
            Kind::Program {
                category: Category::Computer,
                ..
            } => Sort::Computer,
            Kind::Program { .. } | Kind::System(_) => Sort::Program,
            Kind::Foreign { .. } => Sort::Linked,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Profile {
    pub number: AccountNumber,
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Key {
    pub scheme: Scheme,
    pub key: Vec<u8>,
    pub label: Option<String>,
    pub added_at: u64,
}

/// A key whose secret is words on paper, with the sealing key it published.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RecoveryKey {
    pub key: Vec<u8>,
    /// The name of how bytes are sealed to it
    pub scheme: String,
    pub sealing_key: Vec<u8>,
    pub published_at: u64,
}

/// One account: what it shows ([`Card`]) and who acts as it ([`Control`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Account {
    pub number: AccountNumber,
    pub card: Card,
    pub control: Control,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Control {
    /// A user: their own keys, which they add and remove; none once revoked.
    User { keys: Vec<Key> },
    Program {
        manager: AccountNumber,
        category: Category,
        life: Life,
        script: Option<Script>,
    },
    /// A program's own account: the program alone acts as it.
    System { program: ProgramId },
    Foreign {
        link: LinkId,
        account: AccountNumber,
    },
}

/// Whether a program account acts. Suspended keeps its keys, so resuming
/// issues none again; revoked is final and keeps none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Life {
    Active { keys: Vec<Key> },
    Suspended { keys: Vec<Key> },
    Revoked,
}

impl Life {
    pub fn standing(&self) -> Standing {
        match self {
            Life::Active { .. } => Standing::Active,
            Life::Suspended { .. } => Standing::Suspended,
            Life::Revoked => Standing::Revoked,
        }
    }
}

impl Account {
    /// The keys that act as this account: none for a system account or a
    /// revoked program account.
    pub fn keys(&self) -> &[Key] {
        match &self.control {
            Control::User { keys } => keys,
            Control::Program {
                life: Life::Active { keys } | Life::Suspended { keys },
                ..
            } => keys,
            Control::Program {
                life: Life::Revoked,
                ..
            }
            | Control::System { .. }
            | Control::Foreign { .. } => &[],
        }
    }

    pub fn revoked(&self) -> bool {
        match &self.control {
            Control::User { keys } => keys.is_empty(),
            Control::Program { life, .. } => *life == Life::Revoked,
            Control::System { .. } | Control::Foreign { .. } => false,
        }
    }

    pub fn holds(&self, key: &[u8]) -> bool {
        self.keys().iter().any(|held| held.key == key)
    }

    /// What this account is, as the identity role says it.
    pub fn kind(&self) -> Kind {
        match &self.control {
            Control::User { .. } => Kind::User,
            Control::Program {
                manager,
                category,
                life,
                script,
            } => Kind::Program {
                manager: *manager,
                category: *category,
                standing: life.standing(),
                script: script.clone(),
            },
            Control::System { program } => Kind::System(program.clone()),
            Control::Foreign { link, account } => Kind::Foreign {
                link: *link,
                account: *account,
            },
        }
    }

    pub fn nature(&self) -> Option<Nature> {
        self.kind().nature()
    }

    /// How others show this account.
    pub fn profile(&self) -> Profile {
        Profile {
            number: self.number,
            name: self.card.name.clone(),
            kind: self.kind(),
        }
    }
}

/// What an account shows of itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Card {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub bio: Option<String>,
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Status {
    pub text: String,
    pub set_by: Vec<Party>,
}

abi::words! {
    /// What an account is seen at, for each of which it may show a picture of its own.
    pub enum Look {
        /// It has no work.
        Asleep = 0,
        /// It is at work.
        Working = 1,
        /// At work a moment on: shown in turn with Working for as long as the work goes on.
        WorkingOn = 2,
        /// It waits for a person's answer.
        Asking = 3,
        /// It has just finished.
        Glad = 4,
        /// Its work failed and does not go on.
        Stuck = 5,
    }
}

/// The picture an account shows for a look. It crosses in an [`Open`](abi::open::Open), as [`Known`](crate::Known) does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub look: Look,
    pub picture: BlobId,
}
