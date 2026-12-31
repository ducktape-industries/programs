//! The `confirming` trait: what a program says of an op that somebody is about to send it. The app asks it
//! as it puts up its card before the op goes, and shows the words in place of the op's fields: first what
//! changes, then who else has to approve and what tells a right request from a wrong one, each with the
//! name, the version and the time it stands at now. A program that has no such words, as one without the
//! trait, leaves the card with the op's own description (the describe crate).
//!
//! What an op has sent or put up in its signer's name, a letter say, the program shows as whoever gets it will
//! see it (`Sheet`), since no words about a text stand for reading it.
//!
//! An op that carries another program's op is said by asking that program in turn (`words_of`), so each
//! program words what it changes itself, and nobody else words it for it.
#[macro_use(say)]
extern crate sentence as _;

mod time;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask_of};
use program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx};
use sentence::kit::Pack;

pub use time::{in_blocks, takes_effect, takes_effect_by, utc_day};

program::within!("confirming", of_an_address);

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What the op would change as things stand now, in each language the program brings. None where the
    /// program has no words for it, or cannot read it.
    #[ask(Reply::Words(Vec<Said>))]
    Words(Sending) = 0,
    /// What the op has sent or put up, as whoever gets it will see it, in the same languages. None where it
    /// does nothing of the kind.
    #[ask(Reply::Sheet(Vec<Shown>))]
    Sheet(Sending) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Words(Vec<Said>) = 0,
    Sheet(Vec<Shown>) = 1,
}

/// An op, as somebody is about to send it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sending {
    pub op: Vec<u8>,
    /// Whose yes the card waits for.
    pub by: Option<AccountNumber>,
    /// Others have to approve it after that yes, so what it changes takes effect from theirs on.
    pub once_approved: bool,
    /// The milliseconds the network keeps between two blocks, said by the validators' program as it hands on
    /// an op of a vote: it is answering then, so nobody it asks can ask it back. None from anybody else.
    pub block_time: Option<u64>,
}

/// The words in one language, by its tag.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Said {
    pub language: String,
    pub words: Words,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Words {
    /// What changes, in one line.
    pub title: String,
    /// What else has to happen first, and what follows, a sentence each.
    pub follows: Vec<String>,
    pub facts: Vec<Fact>,
    /// False where the op holds something that none of this says: the card then shows its fields as well.
    pub is_whole: bool,
}

/// The sheet in one language, by its tag.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub language: String,
    pub sheet: Sheet,
}

/// A text the op has sent or put up, whole, with what stands in its place until then.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sheet {
    /// What it is, as the heading over it: "The email people get".
    pub label: String,
    pub paper: Paper,
    /// What stands there now and this takes the place of.
    pub instead_of: Option<Paper>,
    /// Of its examples, what they are and who puts what in their place.
    pub examples: Option<String>,
}

/// The lines at its head, then its text, which breaks into lines where it holds a line feed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Paper {
    pub heads: Vec<Head>,
    pub text: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Head {
    pub label: String,
    pub said: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub text: String,
    /// It stands for something that differs each time.
    pub is_example: bool,
}

impl Run {
    pub fn said(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            is_example: false,
        }
    }

    pub fn example(text: impl Into<String>) -> Run {
        Run {
            text: text.into(),
            is_example: true,
        }
    }
}

impl Head {
    pub fn new(label: impl Into<String>, said: Vec<Run>) -> Head {
        Head {
            label: label.into(),
            said,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

impl Fact {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Fact {
        Fact {
            label: label.into(),
            value: value.into(),
        }
    }
}

impl Words {
    pub fn of(title: impl Into<String>) -> Words {
        Words {
            title: title.into(),
            follows: Vec::new(),
            facts: Vec::new(),
            is_whole: true,
        }
    }

    pub fn title_as_sentence(&self) -> String {
        let mut title = self.title.clone();
        if !title.ends_with('?') {
            title.push('.');
        }
        title
    }

    pub fn follows(mut self, sentence: impl Into<String>) -> Words {
        self.follows.push(sentence.into());
        self
    }

    pub fn fact(self, label: impl Into<String>, value: impl Into<String>) -> Words {
        self.facts([Fact::new(label, value)])
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = Fact>) -> Words {
        self.facts.extend(facts);
        self
    }

    pub fn in_part(mut self) -> Words {
        self.is_whole = false;
        self
    }
}

pub trait Confirming {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error>;

    fn sheet(_: &QueryCtx, _: Sending) -> Result<Vec<Shown>, Error> {
        Ok(Vec::new())
    }
}

pub fn take<C: Confirming>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<C: Confirming>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Words(sending) => C::words(ctx, sending).map(Reply::Words),
        Query::Sheet(sending) => C::sheet(ctx, sending).map(Reply::Sheet),
    }
}

/// What `say` says in each language that `pack` brings, English first.
pub fn in_each(pack: &Pack, say: impl Fn() -> Words) -> Vec<Said> {
    let said = pack.in_each(say).into_iter();
    said.map(|(language, words)| Said {
        language: language.to_owned(),
        words,
    })
    .collect()
}

/// The words for `language` among `said`, else the English.
pub fn in_language<'a>(said: &'a [Said], language: &str) -> Option<&'a Words> {
    let by = |tag: &str| said.iter().find(|said| said.language == tag);
    by(language).or_else(|| by("en")).map(|said| &said.words)
}

/// The sheet that `draw` draws in each language that `pack` brings, English first.
pub fn sheet_in_each(pack: &Pack, draw: impl Fn() -> Sheet) -> Vec<Shown> {
    let drawn = pack.in_each(draw).into_iter();
    drawn
        .map(|(language, sheet)| Shown {
            language: language.to_owned(),
            sheet,
        })
        .collect()
}

/// The sheet for `language` among `shown`, else the English.
pub fn sheet_in_language<'a>(shown: &'a [Shown], language: &str) -> Option<&'a Sheet> {
    let by = |tag: &str| shown.iter().find(|shown| shown.language == tag);
    by(language).or_else(|| by("en")).map(|shown| &shown.sheet)
}

/// What `program` says of an op that is for it: none where it says nothing, or has no such trait.
pub fn words_of(ctx: &QueryCtx, program: &ProgramId, sending: Sending) -> Vec<Said> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Words(sending)) {
        Ok(Reply::Words(said)) => said,
        Ok(Reply::Sheet(_)) | Err(_) => Vec::new(),
    }
}

/// Names one after another, as a sentence holds them.
pub fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [names @ .., last] => say!(names_and_last, names = names.join(", "), last),
    }
}

sentence::sentences!();

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
