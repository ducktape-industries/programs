//! What a trigger is set on: the figures it reads, for which things, how each has to stand, for how many
//! readings in a row, and who is woken.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// What a share or a multiple is written in: 1500000 is one and a half times, 200000 is 20%.
pub const MILLION: u64 = 1_000_000;

/// Which value of a figure is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Span {
    /// What the newest reading said.
    Reading = 0,
    /// Over the hour up to it.
    Hour = 1,
    /// Over the day up to it.
    Day = 2,
}

/// What a value is held against.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Than {
    /// This value, in the figure's own unit.
    Number(u64) = 0,
    /// So many millionths of what the same thing was over the same hour or day a week before.
    WeekBefore(u64) = 1,
    /// So many millionths of what another figure, by its id, says of the same thing over the same span.
    ShareOf { figure: String, millionths: u64 } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Is {
    Over(Than) = 0,
    Under(Than) = 1,
}

impl Is {
    pub fn than(&self) -> &Than {
        match self {
            Is::Over(than) | Is::Under(than) => than,
        }
    }
}

/// One thing that has to be so.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Part {
    /// Which one, by its id in metrics' `figures`.
    pub figure: String,
    pub span: Span,
    pub is: Is,
}

/// What a trigger is set to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Terms {
    /// What has happened once it is met, in one line and in the language of those who read it.
    pub words: String,
    /// What it means when it happens, and why the limits are where they are.
    pub why: String,
    /// All of it has to be so of one and the same thing. It is judged each time the first one's
    /// figure is read.
    pub when: Vec<Part>,
    /// The things of the figure it is about; empty for each one there is, also those still to come.
    pub things: Vec<String>,
    pub except: Vec<String>,
    /// For how many readings in a row it has to be so, and then no longer so to be back.
    pub readings: u32,
    /// Who is woken, in this order: the first of them who acts then.
    pub wake: Vec<AccountNumber>,
}

impl Terms {
    /// Every figure it reads, the one it is judged on first.
    pub fn figures(&self) -> impl Iterator<Item = &String> {
        self.when.iter().flat_map(|part| {
            let other = match part.is.than() {
                Than::ShareOf { figure, .. } => Some(figure),
                Than::Number(_) | Than::WeekBefore(_) => None,
            };
            std::iter::once(&part.figure).chain(other)
        })
    }

    /// Which of the things it names, and does not leave out, are none of these.
    pub fn absent_from(&self, there: &[&String]) -> Vec<String> {
        let named = self.things.iter().filter(|thing| self.is_about(thing));
        named
            .filter(|thing| !there.contains(thing))
            .cloned()
            .collect()
    }

    pub fn is_about(&self, thing: &str) -> bool {
        let is_named = |things: &[String]| things.iter().any(|named| named == thing);
        match is_named(&self.except) {
            true => false,
            false => self.things.is_empty() || is_named(&self.things),
        }
    }
}
