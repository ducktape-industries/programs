//! The `figures` trait: which of a program's own answers are worth following over time, such as how many
//! orders wait. One that implements it has them read and kept wherever the network does that; one that does
//! not is followed too, by what the computers count of it and what somebody defines from outside.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx, code};
use sentence::kit::Pack;

program::within!("figures", of_an_address);

/// What a figure counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Unit {
    /// Things.
    Count = 0,
    /// How much of a whole, in millionths: 50000 is 5%.
    Millionths = 1,
    Microseconds = 2,
    Bytes = 3,
}

/// What something is called in another language than English, by its tag, like ko.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Named {
    pub tag: String,
    pub title: String,
}

/// What a figure is called and means in another language than English, by its tag, like ko.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tongue {
    pub tag: String,
    pub title: String,
    pub meaning: String,
}

impl Named {
    pub fn each<T: Into<String>>(pack: &Pack, say: impl Fn() -> T) -> (String, Vec<Named>) {
        let mut said = pack.in_each(|| say().into()).into_iter();
        let (_, english) = said.next().unwrap_or_default();
        let also = said.map(|(tag, title)| Named {
            tag: tag.to_owned(),
            title,
        });
        (english, also.collect())
    }
}

/// A title and a meaning in English, and in each other language somebody wrote them in.
pub type Worded = (String, String, Vec<Tongue>);

impl Tongue {
    pub fn each<T: Into<String>>(pack: &Pack, say: impl Fn() -> (T, T)) -> Worded {
        let said = || {
            let (title, meaning) = say();
            (title.into(), meaning.into())
        };
        let mut said = pack.in_each(said).into_iter();
        let (_, (title, meaning)) = said.next().unwrap_or_default();
        let also = said.map(|(tag, (title, meaning))| Tongue {
            tag: tag.to_owned(),
            title,
            meaning,
        });
        (title, meaning, also.collect())
    }
}

/// Things of one sort, such as AI models or repositories. Figures with the same `name` here are of the
/// same things, whoever tells them. `title` is what people read above a list of them, in English.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kind {
    pub name: String,
    pub title: String,
    pub also: Vec<Named>,
}

/// What a figure is of, and how each of its things is written.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Of {
    /// The network as a whole: its one thing is the empty text.
    Network = 0,
    /// Each program, by its id.
    Programs = 1,
    /// Each part of a program of this sort, such as its ops: the program's id, a space, and what the
    /// program's code names the part.
    Parts(Kind) = 2,
    /// Each account, by its number.
    Accounts = 3,
    /// Each computer, by its key in hex.
    Computers = 4,
    /// Anything else, by what people call it.
    Things(Kind) = 5,
}

/// What a figure is over some time, from what is read of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Takes {
    /// What was read stands by itself, such as how many wait: over an hour it is their mean.
    Standing = 0,
    /// What was read only grows, such as all there have been: over an hour it is how many came.
    Growing = 1,
    /// What was read is two totals that only grow, the first for each one of the second, such as how
    /// long every answer took and how many there were: over an hour it is the mean of that hour's.
    Mean = 2,
    /// What was read is a time (ms), such as when the oldest came: the figure is how long ago.
    Since = 3,
    /// What was read is a mean's total and, where its second one would stand, how many were how large: a
    /// list of `[bucket, count]` as `abi::spread::Spread` keeps one, both only ever growing. Over an hour
    /// it is the mean of that hour's too, and also what 95 of 100 of them stayed under.
    Spread = 4,
}

/// Where in a program's answer a figure is. `query` is JSON as network_query takes it, such as
/// `{"orders": {"page": {"limit": 100}}}`, and `at` a place in the reply by the names network_query
/// shows, such as `/orders/items`: a number there is itself, a list is how many it holds, a yes is one,
/// and nothing there is nothing to say. A step `*` is each of a list; `thing` says where each says what
/// it is called, through the same list (`/orders/items/*/shop`), two called alike are added up, and
/// without it all are. `per` is where a mean's second total stands, or the list of its spread.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Source {
    pub query: String,
    pub at: String,
    pub thing: Option<String>,
    pub per: Option<String>,
}

/// A figure made of what a program answers. `title` and `meaning` are what people read, in English.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Definition {
    pub title: String,
    pub meaning: String,
    pub also: Vec<Tongue>,
    pub unit: Unit,
    pub of: Of,
    pub takes: Takes,
    pub source: Source,
}

/// A figure of a program's own. `word` is what everything names it by, with the program, on every
/// network: in each version of the code the same word is the same thing, wherever that version reads it
/// from, so what is counted otherwise, in another unit or of other things takes another word.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Own {
    pub word: String,
    pub figure: Definition,
}

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    Figures = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Figures(Vec<Open<Own>>) = 0,
}

/// The figures a program's code says of its own answers, the same wherever it runs.
pub trait Figures {
    fn figures() -> Vec<Own>;
}

pub fn take<F: Figures>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<F: Figures>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Figures => Ok(Reply::Figures(F::figures().iter().map(Open::of).collect())),
    }
}

fn is_from_before_traits(refused: &Error) -> bool {
    refused.code == code::INVALID_INPUT
}

pub fn figures_of(ctx: &QueryCtx, program: ProgramId) -> Result<Vec<Own>, Error> {
    match ask_of::<Op>(ctx, program, &Query::Figures) {
        Ok(Reply::Figures(figures)) => Ok(figures.iter().filter_map(Open::read).collect()),
        Err(refused) if refused.code == code::UNSUPPORTED => Ok(Vec::new()),
        Err(refused) if is_from_before_traits(&refused) => Ok(Vec::new()),
        Err(refused) => Err(refused),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
