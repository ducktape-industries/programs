//! Whether new code may replace the code a program runs: its interface read against the live code's
//! (`breaks`), and each program it calls against the code that program runs when it lands (`meets`),
//! over sections each caller reads its own way (on chain, or a view through its host).
use borsh::BorshDeserialize;
use borsh::schema::BorshSchemaContainer;

use super::{CALLS_SECTION, Callee, Calls, SECTION, diff};
use crate::answers::{self, Routes};
use crate::requires::{self, Stated};

#[cfg(test)]
mod tests;

pub type Read = Result<Option<Vec<u8>>, String>;

/// Two sections of the code a called program runs: its interface, and which replies answer each of its
/// queries ([`answers::SECTION`]; code that carries none may answer a query by any reply).
pub struct Runs {
    pub interface: Read,
    pub answers: Read,
}

pub fn interface(read: Read, whose: &str) -> Result<BorshSchemaContainer, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let section = section.ok_or_else(|| format!("{whose} carries no {SECTION} section"))?;
    BorshSchemaContainer::try_from_slice(&section)
        .map_err(|_| format!("{whose}'s {SECTION} section is no interface"))
}

pub fn breaks(live: Read, new: Read, new_whose: &str) -> Option<String> {
    let compared = interface(live, "the live code").and_then(|was| {
        let is = interface(new, new_whose)?;
        diff::differences(&was, &is)
            .map_err(|why| format!("the two interfaces could not be compared: {why}"))
    });
    let found = match compared {
        Ok(found) => found,
        Err(why) => return Some(why),
    };
    let breaking: Vec<String> = found
        .iter()
        .filter(|difference| difference.change == diff::Change::Breaking)
        .map(ToString::to_string)
        .collect();
    match breaking.is_empty() {
        true => None,
        false => Some(format!(
            "its code reads the live code's old bytes otherwise: {}",
            breaking.join("; ")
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
) -> Result<String, String> {
    match callee {
        Callee::Program(name) => Ok(name.clone()),
        Callee::Role(role) => filled_by(role)
            .ok_or_else(|| format!("it calls the role {role}, which no program fills here")),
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
pub fn meets(callee: &str, built_against: &[u8], runs: Option<Runs>) -> Option<String> {
    let Some(runs) = runs else {
        return Some(format!("it calls {callee}, which does not run here"));
    };
    let Ok(built_against) = BorshSchemaContainer::try_from_slice(built_against) else {
        return Some(format!(
            "the interface of {callee} it was built against is no interface"
        ));
    };
    let whose = format!("the code {callee} runs");
    let met = interface(runs.interface, &whose).and_then(|interface| {
        let routes = routes(runs.answers, &whose)?;
        diff::met(&built_against, &interface, &routes)
            .map_err(|why| format!("{callee}'s interface could not be compared: {why}"))
    });
    let met = match met {
        Ok(met) => met,
        Err(why) => return Some(why),
    };
    let met: Vec<String> = met
        .iter()
        .map(|(request, difference)| format!("{request}: {difference}"))
        .collect();
    match met.is_empty() {
        true => None,
        false => Some(format!(
            "it calls {callee}, which runs here otherwise than it was built against: {}",
            met.join("; ")
        )),
    }
}

fn routes(read: Read, whose: &str) -> Result<Routes, String> {
    let section = read.map_err(|message| format!("{whose} could not be read: {message}"))?;
    let routes = section.map(|section| answers::read(&section)).transpose();
    let routes = routes.map_err(|refusal| format!("{whose}: {}", refusal.message))?;
    Ok(routes.unwrap_or_default())
}
