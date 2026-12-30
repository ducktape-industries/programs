//! The codes a network runs, and whether each still understands whomever it asks as that one runs there.
//! Every code says itself whom it calls, whom its view asks and what it answers, and
//! `program::schema::judge` holds the two against each other, as it does for release and the Software page.
//! A trait's asker and the program that fills its role speak a version in common too, or programs lands neither.
use std::fmt;
use std::fs;
use std::path::Path;

use program::crosspond::{self, Spoken, versions_in};
use program::requires::{self, Stated};
use program::schema::judge::{self, BuiltAgainst, Call, Reason, Runs};
use program::schema::{CALLS_SECTION, Callee, SECTION as SCHEMA_SECTION};
use program::{answers, asks};
use toml::{Table, Value};

use crate::{Result, section};

/// A code that runs, and what others reach it by.
pub struct Running {
    pub name: String,
    /// The names it had, by which code from before a rename still calls it.
    pub before: Vec<String>,
    pub fills: Vec<String>,
    pub says: Says,
}

/// What a code says of itself.
pub struct Says {
    /// What it answers; none for a view with no program behind it.
    answers: Option<Runs>,
    /// Whom it calls and its view asks, or why it can't be told.
    asks: std::result::Result<Vec<Call>, String>,
    /// Each protocol and trait it answers by, with the versions it speaks.
    speaks: Spoken,
    needs: Option<Stated>,
}

/// A code that gets no answer it can read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmet {
    pub asker: String,
    pub why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// It doesn't say whom it asks.
    Unsaid(String),
    /// Whom it can't do without runs nowhere here.
    Absent(Reason),
    /// `asked` takes it, or answers it, otherwise than it was built for.
    Differs { asked: String, reason: Reason },
    /// It asks `role` by a trait of whose versions `filler` speaks none it knows. programs lets neither of
    /// the two land so, whatever the one asks of the other.
    Unspoken { role: String, filler: String },
}

impl fmt::Display for Unmet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let asker = &self.asker;
        match &self.why {
            Why::Unsaid(why) => write!(f, "{asker}: {why}"),
            Why::Absent(reason) => write!(f, "{asker}: {reason}"),
            Why::Differs { asked, reason } => write!(f, "{asker} asks {asked}: {reason}"),
            Why::Unspoken { role, filler } => write!(
                f,
                "{asker} cannot land beside {filler}: it asks {role} by a trait that {filler}, which fills it, speaks no version of. Where both change, they land in one block"
            ),
        }
    }
}

impl Says {
    /// What `code` says, `name` being the program or the view it runs as.
    pub fn read(name: &str, code: &[u8]) -> Result<Says> {
        let said = |name: &str| section(code, name);
        let schema = said(SCHEMA_SECTION)?;
        let calls = match schema {
            Some(_) => judge::calls(Ok(said(CALLS_SECTION)?), "its code"),
            None => Ok(Vec::new()),
        };
        let asked = judge::asks(Ok(said(asks::SECTION)?), "its code");
        let routes = said(answers::SECTION)?;
        let speaks = said(crosspond::SECTION)?;
        let speaks = speaks.map(|spoken| abi::decode(&spoken)).transpose();
        let speaks = speaks
            .map_err(|error| format!("{name}: the versions it speaks do not read: {error:?}"))?;
        Ok(Says {
            answers: schema.map(|schema| Runs::of(name, Ok(Some(schema)), Ok(routes))),
            asks: calls.and_then(|calls| Ok([calls, asked?].concat())),
            speaks: speaks.unwrap_or_default(),
            needs: judge::needs(Ok(said(requires::SECTION)?), name)?,
        })
    }
}

impl Running {
    fn is(&self, callee: &Callee) -> bool {
        match callee {
            Callee::Program(name) => {
                let mut names = [&self.name].into_iter().chain(&self.before);
                names.any(|known| known == name)
            }
            Callee::Role(role) => self.fills.contains(role),
        }
    }
}

/// The codes `file` lists: a `[[runs]]` table for each, with its `name`, the path of its `code`, and
/// where it has any the roles it `fills` and the names it had `before`.
pub fn listed(file: &Path) -> Result<Vec<Running>> {
    let at = |why: String| format!("{}: {why}", file.display());
    let text = fs::read_to_string(file).map_err(|error| at(error.to_string()))?;
    let list: Table = toml::from_str(&text).map_err(|error| at(error.to_string()))?;
    let runs = list.get("runs").and_then(Value::as_array);
    let runs = runs.ok_or_else(|| at("it lists no [[runs]]".to_owned()))?;
    let read = |one: &Value| {
        let word = |key: &str| {
            let word = one.get(key).and_then(Value::as_str);
            word.ok_or_else(|| at(format!("a [[runs]] says no {key}")))
        };
        let words = |key: &str| {
            let words = one.get(key).and_then(Value::as_array).into_iter();
            let words = words.flatten().filter_map(Value::as_str);
            words.map(str::to_owned).collect()
        };
        let (name, path) = (word("name")?, word("code")?);
        let code = fs::read(path).map_err(|error| format!("{path}: {error}"))?;
        Ok(Running {
            name: name.to_owned(),
            before: words("before"),
            fills: words("fills"),
            says: Says::read(name, &code).map_err(|error| format!("{path}: {error}"))?,
        })
    };
    runs.iter().map(read).collect()
}

/// Each code of `running` that gets no answer it can read from another as they run.
pub fn unmet(running: &[Running]) -> Vec<Unmet> {
    let unmet = running.iter().flat_map(|asker| {
        let found = match &asker.says.asks {
            Ok(calls) => unanswered(calls, asker.says.needs.as_ref(), running),
            Err(why) => vec![Why::Unsaid(why.clone())],
        };
        let found = found.into_iter().chain(unspoken(asker, running));
        found.map(move |why| Unmet {
            asker: asker.name.clone(),
            why,
        })
    });
    unmet.collect()
}

/// What is unmet once `name` runs a code that says `new`, and was not before.
pub fn unmet_since(mut running: Vec<Running>, name: &str, new: Says) -> Result<Vec<Unmet>> {
    let before = unmet(&running);
    let replaced = running.iter_mut().find(|one| one.name == name);
    let replaced = replaced.ok_or_else(|| format!("{name} runs nowhere here"))?;
    replaced.says = new;
    let then = unmet(&running).into_iter();
    Ok(then.filter(|one| !before.contains(one)).collect())
}

fn unanswered(calls: &[Call], needs: Option<&Stated>, running: &[Running]) -> Vec<Why> {
    let runs = |name: &String| answering(running, &Callee::Program(name.clone())).is_some();
    let lacks_one = needs.is_some_and(|needs| !needs.programs.iter().all(runs));
    let why = calls.iter().filter_map(|call| {
        let Some((asked, answers)) = answering(running, &call.callee) else {
            let stops = judge::stops(&call.callee, call.by_its_view, needs, lacks_one);
            return stops.then(|| Why::Absent(nobody(&call.callee)));
        };
        let built_against = BuiltAgainst::read(&call.built_against);
        let differs = judge::meets(asked, &built_against, Some(answers))?;
        Some(Why::Differs {
            asked: asked.to_owned(),
            reason: differs.reason(asked),
        })
    });
    why.collect()
}

fn unspoken(asker: &Running, running: &[Running]) -> Vec<Why> {
    let asks = asker.says.needs.iter().flat_map(|needs| &needs.asks);
    let unspoken = asks.filter_map(|asks| {
        let filler = running.iter().find(|one| one.fills.contains(&asks.of))?;
        let speaks = versions_in(filler.says.speaks.clone(), &asks.of);
        let is_answered = asks.versions.iter().any(|version| speaks.contains(version));
        (!is_answered).then(|| Why::Unspoken {
            role: asks.of.clone(),
            filler: filler.name.clone(),
        })
    });
    unspoken.collect()
}

fn answering<'a>(running: &'a [Running], callee: &Callee) -> Option<(&'a str, &'a Runs)> {
    let mut called = running.iter().filter(|one| one.is(callee));
    called.find_map(|one| Some((one.name.as_str(), one.says.answers.as_ref()?)))
}

fn nobody(callee: &Callee) -> Reason {
    match judge::callee(callee, |_| None) {
        Ok(name) => judge::Unmet::Absent.reason(&name),
        Err(reason) => reason,
    }
}
