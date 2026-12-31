//! Words a person approves, with blanks in braces that each letter fills, and what may fill one. Whoever
//! types a value, whoever sends the letter and whoever draws the words all go by what stands here.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const NAME_LETTERS: usize = 60;
pub const WHOM_LETTERS: usize = 80;
pub const SENDER_LETTERS: usize = 80;
pub const SUBJECT_LETTERS: usize = 150;
pub const TEXT_LETTERS: usize = 8000;
/// How many blanks the words have at most.
pub const BLANKS: usize = 20;
/// The most letters any blank takes.
pub const MOST: u32 = 200;

/// Stands for a value that isn't known yet, where it is only asked what it would be part of.
const ANY_VALUE: &str = "xx";
const DOTS: [char; 2] = ['.', '．'];

/// A letter as a person approves it: in its subject and its text, `{name}` stands for the blank so called.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wording {
    /// What it is called where it is listed, and what its program sends it by.
    pub name: String,
    /// Whom it goes to, as whoever approves it reads that: "the guest who booked".
    pub whom: String,
    /// Whose name stands beside the address it comes from.
    pub sender: String,
    pub subject: String,
    pub text: String,
    pub blanks: Vec<Blank>,
}

/// What differs from letter to letter: a line of text, never one that a mail program makes a link of.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Blank {
    pub name: String,
    /// The most letters it takes.
    pub most: u32,
    /// What stands there for whoever reads the words before any letter goes.
    pub example: String,
}

/// Why a value fills no blank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Unfit {
    Empty = 0,
    Long {
        most: u32,
    } = 1,
    /// It breaks a line, or holds another sign of no letter.
    Broken = 2,
    /// It holds something nobody sees, or that turns the letters after it round.
    Hidden = 3,
    /// A mail program would make a link of it.
    Linked = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum NotFilled {
    Lacks {
        blank: String,
    } = 0,
    /// The words have no such blank, or it is filled twice.
    Unknown {
        blank: String,
    } = 1,
    Unfit {
        blank: String,
        how: Unfit,
    } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    pub subject: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Said(&'a str),
    Blank(&'a str),
}

/// The text between its blanks and their names; none where a brace has no other half.
pub fn pieces(text: &str) -> Option<Vec<Piece<'_>>> {
    let mut pieces = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        let (said, from) = rest.split_at(at);
        let (name, after) = from.strip_prefix('{')?.split_once('}')?;
        if name.contains('{') {
            return None;
        }
        pieces.push(Piece::Said(said));
        pieces.push(Piece::Blank(name));
        rest = after;
    }
    pieces.push(Piece::Said(rest));
    pieces.retain(|piece| *piece != Piece::Said(""));
    Some(pieces)
}

/// Whether nobody sees the letter, or it turns those after it round. The two joiners are let be: some
/// scripts, and some pictures, are written with them.
fn is_hidden(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e000}'..='\u{f8ff}'
            | '\u{e0000}'..='\u{e0fff}' | '\u{f0000}'..='\u{10ffff}'
    )
}

fn is_joiner(letter: char) -> bool {
    matches!(letter, '\u{200c}' | '\u{200d}')
}

/// Whether a mail program would read a link, a site or an address out of letters with no space between them.
fn reads_as_a_link(token: &[char]) -> bool {
    let token: String = token.iter().filter(|letter| !is_joiner(**letter)).collect();
    let token = token.to_lowercase();
    let is_marked = ["://", "www.", "@", "＠"]
        .iter()
        .any(|mark| token.contains(mark));
    let letters: Vec<char> = token.chars().collect();
    let names_a_site = letters.windows(4).any(|four| {
        let [before, dot, first, second] = [four[0], four[1], four[2], four[3]];
        before.is_alphanumeric()
            & DOTS.contains(&dot)
            & first.is_alphabetic()
            & second.is_alphabetic()
    });
    is_marked | names_a_site
}

/// How many letters of a token say where its link leads: up to the first slash, question or hash after the
/// site's name.
fn leads(token: &[char]) -> usize {
    let marks = token.windows(3).position(|three| three == [':', '/', '/']);
    let begins = marks.map_or(0, |at| at + 3);
    let ends = token[begins..]
        .iter()
        .position(|letter| matches!(letter, '/' | '?' | '#'));
    ends.map_or(token.len(), |at| begins + at)
}

/// The first blank that has a say in where a link leads, each blank being what `value` answers for it.
fn blank_in_a_link<'a>(pieces: &[Piece<'a>], value: impl Fn(&str) -> String) -> Option<&'a str> {
    let mut letters: Vec<(char, Option<&'a str>)> = Vec::new();
    for piece in pieces {
        match *piece {
            Piece::Said(said) => letters.extend(said.chars().map(|letter| (letter, None))),
            Piece::Blank(name) => {
                letters.extend(value(name).chars().map(|letter| (letter, Some(name))));
            }
        }
    }
    let tokens = letters.split(|(letter, _)| letter.is_whitespace());
    tokens.into_iter().find_map(|token| {
        let plain: Vec<char> = token.iter().map(|(letter, _)| *letter).collect();
        let of_its_link = &token[..leads(&plain)];
        let blank = of_its_link.iter().find_map(|(_, blank)| *blank)?;
        reads_as_a_link(&plain).then_some(blank)
    })
}

/// Whether a value may stand in a blank that takes `most` letters.
pub fn fits(value: &str, most: u32) -> Result<(), Unfit> {
    if value.trim().is_empty() {
        return Err(Unfit::Empty);
    }
    if value.chars().count() > most as usize {
        return Err(Unfit::Long { most });
    }
    if value.chars().any(char::is_control) {
        return Err(Unfit::Broken);
    }
    if value.chars().any(is_hidden) {
        return Err(Unfit::Hidden);
    }
    let letters: Vec<char> = value.chars().collect();
    let is_linked = letters
        .split(|letter| letter.is_whitespace())
        .any(reads_as_a_link);
    match is_linked {
        true => Err(Unfit::Linked),
        false => Ok(()),
    }
}

fn written(what: &str, said: &str, most: usize, lines: bool) -> Result<(), String> {
    if said.trim().is_empty() {
        return Err(format!("{what} says nothing"));
    }
    let letters = said.chars().count();
    if letters > most {
        return Err(format!(
            "{what} takes {most} letters, and this has {letters}"
        ));
    }
    let is_odd =
        |letter: &char| (letter.is_control() & !(lines & (*letter == '\n'))) | is_hidden(*letter);
    match said.chars().find(is_odd) {
        Some(odd) => Err(format!("{what} holds {odd:?}, which nobody would see")),
        None => Ok(()),
    }
}

impl Wording {
    /// Why these are no words to put before anybody.
    pub fn check(&self) -> Result<(), String> {
        written("the name", &self.name, NAME_LETTERS, false)?;
        written("whom it goes to", &self.whom, WHOM_LETTERS, false)?;
        written("the sender's name", &self.sender, SENDER_LETTERS, false)?;
        written("the subject", &self.subject, SUBJECT_LETTERS, false)?;
        written("the text", &self.text, TEXT_LETTERS, true)?;
        if self.blanks.len() > BLANKS {
            return Err(format!("the words take {BLANKS} blanks at most"));
        }
        let mut used = Vec::new();
        for (what, text) in [("subject", &self.subject), ("text", &self.text)] {
            let pieces = pieces(text).ok_or_else(|| {
                format!("the {what} has a brace without its other half: {{name}} is a blank, and braces stand for nothing else")
            })?;
            if let Some(blank) = blank_in_a_link(&pieces, |_| ANY_VALUE.to_owned()) {
                return Err(format!(
                    "the blank {blank:?} would say where a link in the {what} leads: put it after the site's name and a slash, or a space beside it"
                ));
            }
            used.extend(pieces.into_iter().filter_map(|piece| match piece {
                Piece::Blank(name) => Some(name),
                Piece::Said(_) => None,
            }));
        }
        if let Some(unsaid) = used.iter().find(|name| self.blank(name).is_none()) {
            return Err(format!(
                "{{{unsaid}}} is in the words and not among their blanks"
            ));
        }
        for (at, blank) in self.blanks.iter().enumerate() {
            blank.check()?;
            if self.blanks[..at]
                .iter()
                .any(|other| other.name == blank.name)
            {
                return Err(format!("two blanks are called {:?}", blank.name));
            }
            if !used.contains(&blank.name.as_str()) {
                return Err(format!(
                    "the blank {:?} stands nowhere in the words",
                    blank.name
                ));
            }
        }
        self.filled(&self.examples())
            .map(drop)
            .map_err(|not| format!("with their examples, {}", not.said()))
    }

    fn blank(&self, name: &str) -> Option<&Blank> {
        self.blanks.iter().find(|blank| blank.name == name)
    }

    pub fn examples(&self) -> Vec<(String, String)> {
        let blanks = self.blanks.iter();
        blanks
            .map(|blank| (blank.name.clone(), blank.example.clone()))
            .collect()
    }

    /// The pieces of a text of these words, each blank by its example in place of its name.
    pub fn in_examples<'a>(&'a self, text: &'a str) -> Vec<Piece<'a>> {
        let Some(pieces) = pieces(text) else {
            return vec![Piece::Said(text)];
        };
        let shown = pieces.into_iter().map(|piece| match piece {
            Piece::Said(said) => Piece::Said(said),
            Piece::Blank(name) => Piece::Blank(
                self.blank(name)
                    .map_or(name, |blank| blank.example.as_str()),
            ),
        });
        shown.collect()
    }

    /// The letter these words are with each blank filled by the value that goes by its name.
    pub fn filled(&self, values: &[(String, String)]) -> Result<Filled, NotFilled> {
        let value = |name: &str| {
            values
                .iter()
                .find(|(blank, _)| blank == name)
                .map(|(_, value)| value)
        };
        for (at, (name, _)) in values.iter().enumerate() {
            let is_twice = values[..at].iter().any(|(earlier, _)| earlier == name);
            if is_twice | self.blank(name).is_none() {
                return Err(NotFilled::Unknown {
                    blank: name.clone(),
                });
            }
        }
        let unfit = |blank: &str, how| NotFilled::Unfit {
            blank: blank.to_owned(),
            how,
        };
        for blank in &self.blanks {
            let value = value(&blank.name).ok_or_else(|| NotFilled::Lacks {
                blank: blank.name.clone(),
            })?;
            fits(value, blank.most).map_err(|how| unfit(&blank.name, how))?;
        }
        let said = |name: &str| value(name).cloned().unwrap_or_default();
        let fill = |text: &str| {
            let pieces = pieces(text).unwrap_or_else(|| vec![Piece::Said(text)]);
            match blank_in_a_link(&pieces, said) {
                Some(blank) => Err(unfit(blank, Unfit::Linked)),
                None => Ok((pieces.iter())
                    .map(|piece| match piece {
                        Piece::Said(said) => (*said).to_owned(),
                        Piece::Blank(name) => said(name),
                    })
                    .collect()),
            }
        };
        Ok(Filled {
            subject: fill(&self.subject)?,
            text: fill(&self.text)?,
        })
    }
}

impl Blank {
    fn check(&self) -> Result<(), String> {
        written("a blank's name", &self.name, NAME_LETTERS, false)?;
        let takes_some = (1..=MOST).contains(&self.most);
        if !takes_some {
            return Err(format!(
                "the blank {:?} takes from 1 to {MOST} letters",
                self.name
            ));
        }
        Ok(())
    }
}

impl Unfit {
    pub fn said(self) -> String {
        match self {
            Unfit::Empty => "is empty".to_owned(),
            Unfit::Long { most } => format!("is longer than {most} letters"),
            Unfit::Broken => "breaks a line".to_owned(),
            Unfit::Hidden => "holds something nobody would see".to_owned(),
            Unfit::Linked => {
                "would be a link: where it has a full stop, put a space after it".to_owned()
            }
        }
    }
}

impl NotFilled {
    pub fn said(&self) -> String {
        match self {
            NotFilled::Lacks { blank } => format!("the blank {blank:?} is left out"),
            NotFilled::Unknown { blank } => format!("the words have no blank {blank:?} to fill"),
            NotFilled::Unfit { blank, how } => format!("what fills {blank:?} {}", how.said()),
        }
    }
}
