//! A request that asks people to approve a vote: whom it still waits on, and who turned it down (README).
use schedule_view::known;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::who;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub motion: Vec<u8>,
    pub waits_on: Vec<Person>,
    pub declined: Vec<Person>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub account: u64,
    pub name: String,
}

impl Request {
    pub fn waits(&self) -> bool {
        !self.waits_on.is_empty()
    }

    pub fn waits_on(&self, account: Option<u64>) -> bool {
        let mut people = self.waits_on.iter();
        people.any(|person| Some(person.account) == account)
    }
}

async fn people(host: &Host, accounts: &[u64]) -> Result<Vec<Person>, Error> {
    let people = accounts.iter().map(|account| async move {
        let name = who::name(host, *account).await?;
        let account = *account;
        Ok::<_, Error>(Person { account, name })
    });
    futures::future::try_join_all(people).await
}

/// None where the network's valset is from before it could ask.
pub async fn read(host: &Host) -> Result<Option<Vec<Request>>, Error> {
    let asked = host.query_all(|page| valset_contract::ask::Asked { page });
    let Some(asked) = known(asked.await)? else {
        return Ok(None);
    };
    let requests = asked
        .iter()
        .filter_map(|row| row.read())
        .map(|asked| async move {
            Ok::<_, Error>(Request {
                motion: asked.motion.bytes().to_vec(),
                waits_on: people(host, &asked.waits_on).await?,
                declined: people(host, &asked.declined).await?,
            })
        });
    futures::future::try_join_all(requests).await.map(Some)
}
