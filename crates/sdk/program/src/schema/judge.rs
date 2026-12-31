//! Whether new code may replace the code a program runs: its interface read against the live code's
//! (`breaks`), each program it calls against the code that one runs when it lands (`meets`), and whether
//! the code before may come back (`no_way_back`) or would run at all (`runs_again`), over sections each
//! caller reads its own way.
use std::fmt;

use borsh::schema::BorshSchemaContainer;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use super::{CALLS_SECTION, Callee, Calls, SECTION, TAKES_BY_TRAIT, diff};
use crate::answers::{self, Routes};
use crate::asks;
use crate::features;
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

    /// Why code waits for `program`, which it split off (`Program::SPLIT_OFF`) and which runs nowhere.
    pub fn split_off(program: &str) -> Self {
        Self::says(format!(
            "{program} does now what the version that runs here still does itself, so it has to run here first."
        ))
    }

    /// Why code waits for newer code of `program` that is on its way too (`Program::LANDS_AFTER`).
    pub fn lands_after(program: &str) -> Self {
        Self::says(format!("The newer {program} that comes too goes in first."))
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
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Unmet {
    /// It runs nowhere here.
    Absent,
    /// It runs an interface the one built against grew from, or lacks nothing but a trait asked of it.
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
    let Some(moves) = walks_since(&was, &is) else {
        return Ok(Some(NoWayBack::Unsaid));
    };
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

// The walks over older rows that the newer code makes and the code before it did not; none where one of
// the two was built before code named its walks.
fn walks_since(before: &BorshSchemaContainer, newer: &BorshSchemaContainer) -> Option<Vec<String>> {
    let walks = super::walks(newer)?;
    let walked = match super::walks(before) {
        Some(walked) => walked,
        None if walks.is_empty() => Vec::new(),
        None => return None,
    };
    let since = walks.into_iter().filter(|walk| !walked.contains(walk));
    Some(since.collect())
}

/// Whether the code before could run again over the rows a newer one wrote, which whoever mends a program
/// that broke has to know. It asks less than [`no_way_back`]: that one offers an undo only where nothing
/// is lost by it and the update after it finds its rows as it left them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunsAgain {
    /// It reads every row of the tables it keeps, and knows nothing of these newer ones.
    Yes { unseen: Vec<String> },
    /// It stops at a row the newer one writes.
    No { unread: Vec<String> },
    /// The two do not tell, for these reasons.
    Unsaid { why: Vec<String> },
}

impl fmt::Display for RunsAgain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const READS: &str = "yes: the code before reads every row the newer one writes";
        match self {
            Self::Yes { unseen } if unseen.is_empty() => f.write_str(READS),
            Self::Yes { unseen } => {
                write!(
                    f,
                    "{READS} in the tables it keeps, and doesn't know {}",
                    unseen.join(", ")
                )
            }
            Self::No { unread } => {
                let unread = unread.join("; ");
                write!(
                    f,
                    "no: the code before can't read a row the newer one writes ({unread})"
                )
            }
            Self::Unsaid { why } => write!(f, "unknown: {}", why.join(", and ")),
        }
    }
}

pub fn runs_again(
    before: &BorshSchemaContainer,
    newer: &BorshSchemaContainer,
) -> Result<RunsAgain, &'static str> {
    let Some(rows) = diff::newer_rows(before, newer)? else {
        let why = vec!["one of the two doesn't say which tables it keeps".to_owned()];
        return Ok(RunsAgain::Unsaid { why });
    };
    if !rows.unread.is_empty() {
        let unread = rows.unread.iter();
        let unread = unread.map(|found| format!("{}: {}", found.at, found.what));
        return Ok(RunsAgain::No {
            unread: unread.collect(),
        });
    }
    let mut why = Vec::new();
    match walks_since(before, newer) {
        Some(walks) if walks.is_empty() => {}
        Some(walks) => why.push(format!(
            "the newer code moves older rows ({})",
            walks.join("; ")
        )),
        None => why.push("one of the two doesn't say which older rows it moves".to_owned()),
    }
    if !rows.let_go.is_empty() {
        let let_go = rows.let_go.join(", ");
        why.push(format!(
            "the newer code no longer keeps {let_go}, which the code before reads"
        ));
    }
    Ok(match why.is_empty() {
        true => RunsAgain::Yes {
            unseen: rows.unseen,
        },
        false => RunsAgain::Unsaid { why },
    })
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

    /// Whether the program says it leaves `feature` out of `role`; no where its code can't be read.
    pub fn leaves_out(&self, role: &str, feature: &str) -> bool {
        let runs = self.0.as_ref();
        runs.is_ok_and(|(interface, _)| features::leaves_out(interface, role, feature))
    }
}

pub fn interface(read: Read, whose: &str) -> Result<BorshSchemaContainer, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let section = section.ok_or_else(|| format!("{whose} carries no {SECTION} section"))?;
    BorshSchemaContainer::try_from_slice(&section)
        .map_err(|_| format!("{whose}'s {SECTION} section is no interface"))
}

/// What the live code wrote that the new one cannot read, or why that could not be told.
pub fn breaking(live: Read, new: Read, new_whose: &str) -> Result<Vec<String>, String> {
    let was = interface(live, "the live code")?;
    let is = interface(new, new_whose)?;
    let found = diff::differences(&was, &is)
        .map_err(|why| format!("the two interfaces could not be compared: {why}"))?;
    let breaking = found
        .iter()
        .filter(|difference| difference.change == diff::Change::Breaking);
    Ok(breaking.map(ToString::to_string).collect())
}

pub fn breaks(live: Read, new: Read, new_whose: &str) -> Option<Reason> {
    match breaking(live, new, new_whose) {
        Ok(breaking) if breaking.is_empty() => None,
        Ok(breaking) => Some(Reason::shown(
            "It cannot read all that the version running here wrote.",
            breaking.join("; "),
        )),
        Err(why) => Some(Reason::unchecked(why)),
    }
}

/// What code sends another program as it runs here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub callee: Callee,
    /// The interface of the callee it was built against ([`BuiltAgainst`]).
    pub built_against: Vec<u8>,
    /// Whether only the view packed into the code sends it.
    pub by_its_view: bool,
}

/// Whether code that states `needs` cannot go in where `callee`, whom it calls, runs nowhere. A view draws
/// without it.
pub fn stops(
    callee: &Callee,
    by_its_view: bool,
    needs: Option<&Stated>,
    lacks_a_stated_program: bool,
) -> bool {
    !by_its_view
        && match (callee, needs) {
            (_, None) => true,
            (Callee::Program(name), Some(needs)) => needs.programs.contains(name),
            (Callee::Role(role), Some(needs)) => {
                needs.roles.contains(role) || lacks_a_stated_program
            }
        }
}

/// Whom a program calls.
pub fn calls(read: Read, whose: &str) -> Result<Vec<Call>, String> {
    let calls = named(read, whose, CALLS_SECTION)?;
    let calls = calls.ok_or_else(|| {
        format!("{whose} carries no {CALLS_SECTION} section, so what it calls is unknown")
    })?;
    Ok(sent(calls, false))
}

/// Whom the view packed into code asks beside those its program calls: nobody, where it holds no view or
/// was packed before views said it.
pub fn asks(read: Read, whose: &str) -> Result<Vec<Call>, String> {
    let asks = named(read, whose, asks::SECTION)?;
    Ok(sent(asks.unwrap_or_default(), true))
}

fn named(read: Read, whose: &str, section: &str) -> Result<Option<Calls>, String> {
    let read = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let named = read.map(|bytes| Calls::try_from_slice(&bytes)).transpose();
    named.map_err(|_| format!("its {section} section names no programs and interfaces"))
}

fn sent(to: Calls, by_its_view: bool) -> Vec<Call> {
    let sent = to.into_iter().map(|(callee, built_against)| Call {
        callee,
        built_against,
        by_its_view,
    });
    sent.collect()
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

/// The interface of a program that code was built against, read once however many codes of that program
/// it is held against.
pub struct BuiltAgainst(Option<BorshSchemaContainer>);

impl BuiltAgainst {
    pub fn read(interface: &[u8]) -> Self {
        Self(BorshSchemaContainer::try_from_slice(interface).ok())
    }
}

/// What keeps code built against `built_against` from calling `callee` as it runs here: each request the
/// code can send that `runs` reads otherwise, or may answer with what the code cannot read. A reply that
/// answers only requests the code does not know keeps nothing, and neither does what is of a feature that
/// `callee` says it leaves out of its role.
pub fn meets(callee: &str, built_against: &BuiltAgainst, runs: Option<&Runs>) -> Option<Unmet> {
    let Some(Runs(runs)) = runs else {
        return Some(Unmet::Absent);
    };
    let BuiltAgainst(Some(built_against)) = built_against else {
        return Some(Unmet::Unlike(format!(
            "the interface of {callee} it was built against is no interface"
        )));
    };
    let (runs, routes) = match runs {
        Ok((interface, routes)) => (interface, routes),
        Err(why) => return Some(Unmet::Unlike(why.clone())),
    };
    let asked = features::less(built_against, runs);
    let built_against = asked.as_ref();
    let met = match diff::met(built_against, runs, routes) {
        Ok(met) => met,
        Err(why) => {
            let why = format!("{callee}'s interface could not be compared: {why}");
            return Some(Unmet::Unlike(why));
        }
    };
    if met.is_empty() {
        return None;
    }
    let of_a_trait = |(request, _): &(diff::Request, diff::Difference)| {
        *request == diff::Request::Op(TAKES_BY_TRAIT.to_owned())
    };
    let lacks_a_trait = met.iter().any(of_a_trait);
    let lacks_that_alone = met.iter().all(of_a_trait);
    let met: Vec<String> = met
        .iter()
        .map(|(request, difference)| format!("{request}: {difference}"))
        .collect();
    let met = met.join("; ");
    let grew = |from, to| diff::grew(from, to, built_against) == Ok(true);
    Some(match !lacks_a_trait && grew(built_against, runs) {
        true => Unmet::Newer(met),
        false if lacks_that_alone || grew(runs, built_against) => Unmet::Older(met),
        false => Unmet::Unlike(met),
    })
}

fn routes(read: Read, whose: &str) -> Result<Routes, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let routes = section.map(|section| answers::read(&section)).transpose();
    let routes = routes.map_err(|refusal| format!("{whose}: {}", refusal.message))?;
    Ok(routes.unwrap_or_default())
}
