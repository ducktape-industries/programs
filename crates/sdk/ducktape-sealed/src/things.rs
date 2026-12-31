//! The keys of what programs keep encrypted for this person by the role `encryption`: an address's mails,
//! a conversation with an agent. Each program's things are asked about under its own name, and this
//! computer pays what it owes them as an app of the person's does.
use encryption_role::Ask;
use encryption_role::device::{Asks, Keys};
use error::Error;
use mls_view::Store as _;

use crate::cli::key::advice;
use crate::net::Net;
use crate::person::Person;
use crate::stop::Stop;

/// This computer's keys as `program`'s own code asks them.
pub struct AsksFor<'a, N: Net> {
    person: &'a Person<N>,
    program: &'static str,
}

impl<N: Net> Asks for AsksFor<'_, N> {
    async fn ask(&self, ask: Ask) -> Result<Vec<u8>, Error> {
        if matches!(ask, Ask::Wait { .. }) {
            self.person.looks_after_its_keys().await?;
        }
        self.person.encryption.answer(self.program, ask).await
    }
}

impl<N: Net> Person<N> {
    pub(crate) fn keys_of(&self, program: &'static str) -> Keys<AsksFor<'_, N>> {
        Keys(AsksFor {
            person: self,
            program,
        })
    }

    async fn does_what_it_owes(&self) -> Result<(), Error> {
        for why in self.encryption.pay(self.account).await? {
            self.hand.log(&format!("a key is still owed: {why}"));
        }
        Ok(())
    }

    pub(crate) async fn looks_after_its_keys(&self) -> Result<(), Error> {
        for why in self.encryption.newest().await?.unsaid {
            self.hand.log(&format!("a key does not open here: {why}"));
        }
        self.does_what_it_owes().await
    }

    /// This computer among the devices that have the account's key, by which each of those things opens.
    pub(crate) async fn enters_for_its_things(&self) -> Result<(), Stop> {
        let stands = self.enters_for_its_key().await?;
        if let Some(advice) = advice(stands) {
            self.hand.log(advice);
        }
        Ok(self.does_what_it_owes().await?)
    }
}
