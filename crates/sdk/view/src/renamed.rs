//! The id a program runs under now: the programs role answers an id the program ran under before
//! with the entry it runs as, so a view compares two ids other programs recorded through it
//! ([`Names`]), or holds every rename at once for the links it draws ([`Renames`]).
use std::collections::BTreeMap;

use programs_contract::ask;

use crate::host::{Error, Host};

#[derive(Default)]
pub struct Names(BTreeMap<String, Option<String>>);

impl Names {
    pub async fn same(&mut self, host: &Host, one: &str, other: &str) -> Result<bool, Error> {
        if one == other {
            return Ok(true);
        }
        let one = self.now(host, one).await?;
        let other = self.now(host, other).await?;
        Ok(one.is_some() && one == other)
    }

    pub async fn now(&mut self, host: &Host, program: &str) -> Result<Option<String>, Error> {
        if let Some(read) = self.0.get(program) {
            return Ok(read.clone());
        }
        let asked = ask::Program(program.to_owned());
        let (_, entry) = host.query(asked).await?;
        let read = entry.map(|entry| entry.program);
        self.0.insert(program.to_owned(), read.clone());
        Ok(read)
    }
}

/// Each id a program ran under before, with the one it runs under now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Renames(BTreeMap<String, String>);

impl Renames {
    pub async fn read(host: Host) -> Result<Renames, Error> {
        let asked = ask::Program(programs_contract::PROGRAM.to_owned());
        let (height, _) = host.query(asked).await?;
        let renames = host.query(ask::Renames(height)).await?;
        Ok(renames.into_iter().collect())
    }

    pub fn now<'a>(&'a self, program: &'a str) -> &'a str {
        self.0.get(program).map_or(program, String::as_str)
    }
}

impl FromIterator<(String, String)> for Renames {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(renames: T) -> Renames {
        Renames(renames.into_iter().collect())
    }
}
