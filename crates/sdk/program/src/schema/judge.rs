//! Whether new code may replace the code a program runs: its interface read against the live code's
//! (`breaks`), each program it calls against the code that one runs when it lands (`meets`), and whether
//! the code before may come back (`no_way_back`), over sections each caller reads its own way.
use std::fmt;

use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;

use super::{CALLS_SECTION, Callee, Calls, SECTION, TAKES_BY_TRAIT, diff};
use crate::answers::{self, Routes};
use crate::requires::{self, Stated};

#[cfg(test)]
mod tests;

pub type Read = Result<Option<Vec<u8>>, String>;

/// Why new code does not go in: what a person has to know, and what its code shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reason {
    pub says: String,
    pub shows: Option<String>,
}

impl Reason {
    pub fn says(says: impl Into<String>) -> Self {
        Self {
            says: says.into(),
            shows: None,
        }
    }

    pub fn shown(says: impl Into<String>, shows: String) -> Self {
        Self {
            says: says.into(),
            shows: Some(shows),
        }
    }

    pub fn unchecked(why: String) -> Self {
        Self::shown("Its code could not be checked.", why)
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.shows {
            Some(shows) => write!(f, "{} In its code: {shows}.", self.says),
            None => f.write_str(&self.says),
        }
    }
}

/// How a program that code calls differs from the one the code was built against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unmet {
    /// It runs nowhere here.
    Absent,
    /// It runs an interface the one built against grew from, or implements a trait asked of it not yet.
    Older(String),
    /// It runs one that grew from the one built against.
    Newer(String),
    /// Neither grew from the other, or the two could not be compared.
    Unlike(String),
}

impl Unmet {
    pub fn comes_first(&self) -> bool {
        matches!(self, Self::Absent | Self::Older(_))
    }

    pub fn ends_with_an_update(&self) -> bool {
        matches!(self, Self::Older(_) | Self::Newer(_))
    }

    pub fn reason(self, callee: &str) -> Reason {
        match self {
            Self::Absent => Reason::says(format!("{callee} has to run here first.")),
            Self::Older(shows) => {
                Reason::shown(format!("{callee} has to be updated first."), shows)
            }
            Self::Newer(shows) => Reason::shown(
                format!(
                    "It was made for an older {callee} than the one that runs here, so it waits for a newer version of its own."
                ),
                shows,
            ),
            Self::Unlike(shows) => Reason::shown(
                format!("It was made for another {callee} than the one that runs here."),
                shows,
            ),
        }
    }
}

/// Why the version before cannot come back over what the newer one wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoWayBack {
    /// It cannot be told whether the newer one walks old rows the one before did not: the code of one
    /// of them was built before code named its walks.
    Unsaid,
    /// The newer one walks old rows the one before did not, under these names.
    Moves(Vec<String>),
    /// The two do not keep the same tables of the same rows.
    Keeps(Vec<String>),
    /// The newer one takes on these roles, which stay with the program and the one before never filled.
    /// Which roles a program fills is its network's to say, so the asker of `no_way_back` tells this.
    Fills(Vec<String>),
    /// The code of one of them could not be read.
    Unread(String),
}

impl NoWayBack {
    pub fn shows(&self) -> Option<String> {
        match self {
            Self::Unsaid => None,
            Self::Moves(walks) => Some(format!("it moves {}", walks.join(", "))),
            Self::Keeps(differences) => Some(differences.join("; ")),
            Self::Fills(roles) => Some(format!("it fills {}", roles.join(", "))),
            Self::Unread(why) => Some(why.clone()),
        }
    }
}

pub fn no_way_back(newer: Read, before: Read) -> Option<NoWayBack> {
    kept_alike(newer, before).unwrap_or_else(|why| Some(NoWayBack::Unread(why)))
}

fn kept_alike(newer: Read, before: Read) -> Result<Option<NoWayBack>, String> {
    let is = interface(newer, "the newer code")?;
    let was = interface(before, "the code before")?;
    let Some(walks) = super::walks(&is) else {
        return Ok(Some(NoWayBack::Unsaid));
    };
    let walked = match super::walks(&was) {
        Some(walked) => walked,
        None if walks.is_empty() => Vec::new(),
        None => return Ok(Some(NoWayBack::Unsaid)),
    };
    let moves: Vec<String> = (walks.into_iter())
        .filter(|walk| !walked.contains(walk))
        .collect();
    if !moves.is_empty() {
        return Ok(Some(NoWayBack::Moves(moves)));
    }
    let mut differences = Vec::new();
    for (from, to) in [(&is, &was), (&was, &is)] {
        let found = diff::kept(from, to)
            .map_err(|why| format!("what the two keep could not be compared: {why}"))?;
        differences.extend(found.iter().map(ToString::to_string));
    }
    Ok((!differences.is_empty()).then_some(NoWayBack::Keeps(differences)))
}

/// What the code a called program runs reads and answers, read once however many callers it is held
/// against: its interface, and which replies answer each of its queries ([`answers::SECTION`]; code that
/// carries none may answer a query by any reply).
pub struct Runs(Result<(BorshSchemaContainer, Routes), String>);

impl Runs {
    pub fn of(callee: &str, schema: Read, answers: Read) -> Self {
        let whose = format!("the code {callee} runs");
        let read = interface(schema, &whose);
        Self(read.and_then(|interface| Ok((interface, routes(answers, &whose)?))))
    }
}

pub fn interface(read: Read, whose: &str) -> Result<BorshSchemaContainer, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let section = section.ok_or_else(|| format!("{whose} carries no {SECTION} section"))?;
    BorshSchemaContainer::try_from_slice(&section)
        .map_err(|_| format!("{whose}'s {SECTION} section is no interface"))
}

pub fn breaks(live: Read, new: Read, new_whose: &str) -> Option<Reason> {
    let compared = interface(live, "the live code").and_then(|was| {
        let is = interface(new, new_whose)?;
        diff::differences(&was, &is)
            .map_err(|why| format!("the two interfaces could not be compared: {why}"))
    });
    let found = match compared {
        Ok(found) => found,
        Err(why) => return Some(Reason::unchecked(why)),
    };
    let breaking: Vec<String> = found
        .iter()
        .filter(|difference| difference.change == diff::Change::Breaking)
        .map(ToString::to_string)
        .collect();
    match breaking.is_empty() {
        true => None,
        false => Some(Reason::shown(
            "It cannot read all that the version running here wrote.",
            breaking.join("; "),
        )),
    }
}

pub fn calls(read: Read, whose: &str) -> Result<Calls, String> {
    let section = match read {
        Ok(Some(section)) => section,
        Ok(None) => {
            return Err(format!(
                "{whose} carries no {CALLS_SECTION} section, so what it calls is unknown"
            ));
        }
        Err(message) => return Err(format!("{whose} could not be read: {message}")),
    };
    Calls::try_from_slice(&section)
        .map_err(|_| format!("its {CALLS_SECTION} section names no programs and interfaces"))
}

pub fn callee(
    callee: &Callee,
    filled_by: impl Fn(&str) -> Option<String>,
) -> Result<String, Reason> {
    match callee {
        Callee::Program(name) => Ok(name.clone()),
        Callee::Role(role) => filled_by(role).ok_or_else(|| {
            Reason::says(format!(
                "A program that fills the role {role} has to run here first."
            ))
        }),
    }
}

pub fn needs(read: Read, whose: &str) -> Result<Option<Stated>, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let stated = section.map(|section| requires::read(&section)).transpose();
    stated.map_err(|refusal| refusal.message)
}

/// The protocol version this code runs since; none where every version runs it.
pub fn since(read: Read, whose: &str) -> Result<Option<u64>, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let version = section.map(|section| abi::decode(&section)).transpose();
    version.map_err(|refusal| refusal.sentence)
}

pub fn stops(callee: &Callee, needs: Option<&Stated>, lacks_a_stated_program: bool) -> bool {
    match (callee, needs) {
        (_, None) => true,
        (Callee::Program(name), Some(needs)) => needs.programs.contains(name),
        (Callee::Role(role), Some(needs)) => needs.roles.contains(role) || lacks_a_stated_program,
    }
}

/// What keeps code built against `built_against` from calling `callee` as it runs here: each request the
/// code can send that `runs` reads otherwise, or may answer with what the code cannot read. A reply that
/// answers only requests the code does not know keeps nothing.
pub fn meets(callee: &str, built_against: &[u8], runs: Option<&Runs>) -> Option<Unmet> {
    let Some(Runs(runs)) = runs else {
        return Some(Unmet::Absent);
    };
    let Ok(built_against) = BorshSchemaContainer::try_from_slice(built_against) else {
        return Some(Unmet::Unlike(format!(
            "the interface of {callee} it was built against is no interface"
        )));
    };
    let (runs, routes) = match runs {
        Ok((interface, routes)) => (interface, routes),
        Err(why) => return Some(Unmet::Unlike(why.clone())),
    };
    let met = match diff::met(&built_against, runs, routes) {
        Ok(met) => met,
        Err(why) => {
            let why = format!("{callee}'s interface could not be compared: {why}");
            return Some(Unmet::Unlike(why));
        }
    };
    if met.is_empty() {
        return None;
    }
    let lacks_a_trait = met
        .iter()
        .any(|(request, _)| *request == diff::Request::Op(TAKES_BY_TRAIT.to_owned()));
    let met: Vec<String> = met
        .iter()
        .map(|(request, difference)| format!("{request}: {difference}"))
        .collect();
    let met = met.join("; ");
    let grew = |from, to| diff::grew(from, to) == Ok(true);
    Some(match lacks_a_trait || grew(runs, &built_against) {
        true => Unmet::Older(met),
        false if grew(&built_against, runs) => Unmet::Newer(met),
        false => Unmet::Unlike(met),
    })
}

fn routes(read: Read, whose: &str) -> Result<Routes, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let routes = section.map(|section| answers::read(&section)).transpose();
    let routes = routes.map_err(|refusal| format!("{whose}: {}", refusal.message))?;
    Ok(routes.unwrap_or_default())
}
