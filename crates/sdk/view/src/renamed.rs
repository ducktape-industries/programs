//! The id a program runs under now: the programs role answers an id the program ran under before
//! with the entry it runs as, so a view compares two ids other programs recorded through it.
use std::collections::BTreeMap;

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
        let asked = programs_contract::ask::Program(program.to_owned());
        let (_, entry) = host.query(asked).await?;
        let read = entry.map(|entry| entry.program);
        self.0.insert(program.to_owned(), read.clone());
        Ok(read)
    }
}
