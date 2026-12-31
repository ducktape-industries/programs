//! What stands under a name, and what the code there says of itself.
pub use ::program::roster::Section;
use ::program::source::{SECTION, Source};
use ::program::{AccountNumber, ProgramId};
use abi::kernel::programs::Entry;
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::change::Pending;
use crate::holder::Holder;

/// The blob an app draws under `name`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct View {
    pub name: String,
    pub view: abi::BlobId,
}

/// All there is of a name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnderName {
    /// Every id it runs or ran by, the one of now first.
    pub names: Vec<ProgramId>,
    pub program: Option<Entry>,
    /// A screen with no program behind it.
    pub view: Option<View>,
    /// Its changes still to land.
    pub waits: Vec<Pending>,
    /// Who changes it now.
    pub holder: Option<Holder>,
    /// Who alone makes new names under its owner/.
    pub makes_names: Option<Holder>,
    /// The code that takes its last update back.
    pub before: Option<Before>,
    /// Whether the network tells it of every op.
    pub hears_all: bool,
    /// The change that brought the code it runs.
    pub brought: Later<Option<Brought>>,
}

/// When a change of code landed and who made it, none for the vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub height: u64,
    pub time: u64,
    pub by: Option<AccountNumber>,
}

/// The code a name ran before its last change of code landed, at that height and time.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Before {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub height: u64,
    pub time: u64,
    pub undone: bool,
}

/// What some sections of one program's code hold, in the order they were asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CarriedSections {
    pub program: ProgramId,
    pub sections: Vec<Section>,
}

/// A program that runs, its code, and what that code says it was built from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Built {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub source: Provenance,
}

/// What a code says it was built from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Provenance {
    Commit(Source),
    /// A code with no such section.
    Unstamped,
    /// Why the code or its section was not read.
    Unread(String),
}

/// From what the code holds in its [`SECTION`].
impl From<Section> for Provenance {
    fn from(section: Section) -> Self {
        let bytes = match section {
            Section::Read(bytes) => bytes,
            Section::Absent => return Provenance::Unstamped,
            Section::Unread(why) => return Provenance::Unread(why),
        };
        match abi::decode::<Source>(&bytes) {
            Ok(source) => Provenance::Commit(source),
            Err(_) => {
                Provenance::Unread(format!("its {SECTION} section is no repository and commit"))
            }
        }
    }
}

/// Where the sections lie in the code a program runs.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sectioned {
    pub program: ProgramId,
    pub code: abi::BlobId,
    pub layout: SectionLayout,
}

/// What a code is found to be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SectionLayout {
    Module(Vec<CodeSection>),
    NoModule,
    Unread(String),
}

/// Where one section lies in the code's blob.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CodeSection {
    pub name: String,
    pub offset: u64,
    pub len: u64,
}
