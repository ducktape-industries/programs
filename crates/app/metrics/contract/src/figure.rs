//! What stands of a figure: what it is called, what it is of, where it comes from and why it is not read.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use figures_trait::{Definition, Kind, Named, Of, Own, Source, Takes, Tongue, Unit};
use program::ProgramId;

pub const MILLION: u64 = 1_000_000;

/// Which figure, for good: a word for what comes by itself (`ops`, `unread-for`), the program and its own
/// word for what a program's code says (`acme.orders:waiting`), the same on every network, and for what an
/// account made its number (`17`), which is never given to another. People find one by its title.
pub type FigureId = String;

pub fn own_figure(program: &str, word: &str) -> FigureId {
    format!("{}:{word}", program.replace('/', "."))
}

pub fn at_percentile(figure: &str, percentile: u8) -> FigureId {
    format!("{figure}@{percentile}")
}

pub fn figure_and_percentile(id: &str) -> (&str, Option<u8>) {
    let parted = id.rsplit_once('@').and_then(|(figure, percentile)| {
        let number = percentile.parse().ok().filter(|n| (1..100).contains(n))?;
        (at_percentile(figure, number) == id).then_some((figure, Some(number)))
    });
    parted.unwrap_or((id, None))
}

pub fn part_of(program: &str, part: &str) -> String {
    format!("{program} {part}")
}

pub fn program_in(thing: &str) -> &str {
    thing.split(' ').next().unwrap_or(thing)
}

const KEY_IN_HEX: usize = 64;

pub fn is_a_computer(thing: &str) -> bool {
    let is_hex = thing.bytes().all(|byte| byte.is_ascii_hexdigit());
    (thing.len() == KEY_IN_HEX) & is_hex
}

/// What is told of each computer apart is called by what it is and then the computer's key in hex, as
/// `part_of` joins them: these two, where a thing is one of those.
pub fn on_a_computer(thing: &str) -> Option<(&str, &str)> {
    let (what, computer) = thing.rsplit_once(' ')?;
    is_a_computer(computer).then_some((what, computer))
}

#[cfg(test)]
mod tests {
    use super::{figure_and_percentile, on_a_computer, part_of};

    #[test]
    fn a_percentile_is_told_from_the_figure_it_is_of() {
        let parted = [
            ("op-time@95", ("op-time", Some(95))),
            ("acme.orders:wait@5", ("acme.orders:wait", Some(5))),
        ];
        for (id, of) in parted {
            assert_eq!(figure_and_percentile(id), of);
        }
        for id in [
            "op-time",
            "17",
            "op-time@0",
            "op-time@100",
            "op-time@095",
            "op-time@+5",
            "a@b",
        ] {
            assert_eq!(figure_and_percentile(id), (id, None));
        }
    }

    #[test]
    fn a_thing_told_of_each_computer_apart_says_which() {
        let computer = "ab".repeat(32);
        let asks = part_of("acme/orders", "http.next");
        let there = part_of(&asks, &computer);
        assert_eq!(on_a_computer(&there), Some((&*asks, &*computer)));
        assert_eq!(on_a_computer(&asks), None);
        assert_eq!(on_a_computer(&computer), None);
    }
}

/// Whose a figure made of a program's answer is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Maker {
    /// The program's own code says it, under this word in every version, and changes it.
    Program { word: String } = 0,
    /// This account made it from outside.
    Account(AccountNumber) = 1,
}

/// Where a figure comes from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum From {
    /// The computers of the network count it, for every program there is.
    Computers = 0,
    /// It is read out of what a program answers. `is_whole` says that the answer holds all there is:
    /// it is false where a list comes that is no page, since nothing in it tells whether it goes on.
    Asked {
        program: ProgramId,
        source: Source,
        maker: Maker,
        made: u64,
        is_whole: bool,
    } = 1,
    /// metrics says it of its own reading, in each round.
    Rounds = 2,
}

/// Why a figure was not read in full last, and since when. One that rests is asked for no more until it is
/// mended, since asking for it broke off.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Trouble {
    pub why: String,
    pub since: u64,
    pub is_resting: bool,
}

/// When how a figure is read was changed last, and by which account; none where the program's own code
/// brought it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Changed {
    pub at: u64,
    pub by: Option<AccountNumber>,
}

/// A figure this network has.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Figure {
    pub figure: FigureId,
    pub title: String,
    pub meaning: String,
    pub also: Vec<Tongue>,
    pub unit: Unit,
    pub of: Of,
    pub takes: Takes,
    pub from: From,
    pub trouble: Option<Trouble>,
    pub changed: Option<Changed>,
}
