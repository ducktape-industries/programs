//! Whom a vote started here asks, by name, and whose votes valset casts with the press that starts it, as
//! valset and identity answer it for the reader; and the sentences that say so before the press (README).
use std::collections::BTreeMap;

use futures::future::try_join_all;
use identity_contract::NamedOp;
use identity_contract::ask::{AgreedTo, MayActFor};
use serde::{Deserialize, Serialize};
use valset_contract::voters::VOTE;
use view::prelude::*;

use crate::open::Person;
use crate::who::{self, Who};

/// People who vote for the network's validators, each once, and the votes they have: one for each
/// validator.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voices {
    pub people: Vec<Person>,
    pub votes: u64,
}

/// Whom a press of the reader's asks, and who let them have their votes, by entrusting those or by agreeing
/// ahead to what the reader asks. Valset takes none of these for `Motion::UpgradeVouched`, which each
/// person votes for on their own computer and no page starts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voters {
    pub asked: Voices,
    pub cast: Voices,
}

/// `people` as `reader` reads them, who stands first where they are among them.
pub fn named(people: &[Person], reader: Option<u64>) -> String {
    let (you, others): (Vec<&Person>, Vec<&Person>) = people
        .iter()
        .partition(|person| Some(person.account) == reader);
    let you = you.into_iter().map(|_| say!(you).to_owned());
    let others = others.into_iter().map(|person| person.name.clone());
    let names: Vec<String> = you.chain(others).collect();
    design::listed(&names)
}

/// Whether `people` are the reader and nobody else.
pub fn is_the_reader(people: &[Person], reader: Option<u64>) -> bool {
    matches!(people, [one] if Some(one.account) == reader)
}

/// Those of `accounts` whose votes valset casts as `reader` asks for one.
async fn cast_for(host: &Host, reader: Option<u64>, accounts: Vec<u64>) -> Result<Vec<u64>, Error> {
    let Some(by) = reader else {
        return Ok(Vec::new());
    };
    let op = NamedOp {
        program: valset_contract::PROGRAM.to_owned(),
        op: VOTE.to_owned(),
    };
    let entrusted = host.query_where_known(MayActFor {
        by,
        op,
        accounts: accounts.clone(),
    });
    let agreed = host.query_where_known(AgreedTo { by, accounts });
    let (entrusted, agreed) = futures::try_join!(entrusted, agreed)?;
    Ok(entrusted.into_iter().chain(agreed).flatten().collect())
}

impl Voices {
    fn of(voters: &[&Who]) -> Voices {
        let person = |who: &&Who| Some((who.votes_by?, who.person().to_owned()));
        let people: BTreeMap<u64, String> = voters.iter().filter_map(person).collect();
        let people = people.into_iter();
        let people = people.map(|(account, name)| Person { account, name });
        Voices {
            people: people.collect(),
            votes: voters.len() as u64,
        }
    }
}

impl Voters {
    pub async fn read(host: &Host, reader: Option<u64>) -> Result<Voters, Error> {
        let validators = host.query(valset_contract::ask::Validators).await?;
        let each = validators.iter().map(|key| who::read(host, key));
        let each = try_join_all(each).await?;
        Voters::among(host, &each.iter().collect::<Vec<_>>(), reader).await
    }

    /// The same, of validators the page has read already.
    pub async fn among(
        host: &Host,
        validators: &[&Who],
        reader: Option<u64>,
    ) -> Result<Voters, Error> {
        let accounts = validators.iter().filter_map(|who| who.votes_by).collect();
        let cast = cast_for(host, reader, accounts).await?;
        Ok(Voters::of(validators, &cast))
    }

    /// The people who vote for `validators`, where the votes of those in `cast` come with the press.
    pub fn of(validators: &[&Who], cast: &[u64]) -> Voters {
        let voters = validators.iter().copied();
        let voters = voters.filter(|who| who.votes_by.is_some());
        let (cast, asked): (Vec<&Who>, Vec<&Who>) =
            voters.partition(|who| who.votes_by.is_some_and(|by| cast.contains(&by)));
        Voters {
            asked: Voices::of(&asked),
            cast: Voices::of(&cast),
        }
    }

    /// Whether the votes that come with the press pass it, so that nobody is asked.
    pub fn pass_at_once(&self, needed: u64) -> bool {
        self.cast.votes >= needed
    }

    /// Whose approval it takes: theirs who gave it already, or theirs who are asked for it.
    pub fn whose(&self, needed: u64) -> &[Person] {
        match self.pass_at_once(needed) {
            true => &self.cast.people,
            false => &self.asked.people,
        }
    }

    /// Who has to approve it, where `needed` votes pass one.
    pub fn have_to_approve(&self, needed: u64, reader: Option<u64>) -> String {
        if self.pass_at_once(needed) {
            let names = named(&self.cast.people, reader);
            return say!(names_already_agreed_to_it, names);
        }
        let needed = needed - self.cast.votes;
        let Voices { people, votes } = &self.asked;
        let count = people.len() as u64;
        let has_one_vote_each = count == *votes;
        match people.as_slice() {
            [] => say!(it_needs_approval).to_owned(),
            [one] => match Some(one.account) == reader {
                true => say!(you_approve_it_yourself).to_owned(),
                false => say!(name_has_to_approve_it, name = one.name),
            },
            _ if !has_one_vote_each => say!(enough_of_these_people_have).to_owned(),
            _ if needed >= count => say!(all_of_these_people_have).to_owned(),
            _ => say!(needed_of_these_have_to, needed, count),
        }
    }

    /// Whom a press that starts one sends a request.
    pub fn are_asked(&self, reader: Option<u64>) -> String {
        match self.asked.people.as_slice() {
            [] => say!(whoever_votes_here_gets_request).to_owned(),
            [one] => match Some(one.account) == reader {
                true => say!(you_get_request_in_approvals).to_owned(),
                false => say!(name_gets_request_in_approvals, name = one.name),
            },
            several => say!(names_each_get_request_in, names = named(several, reader)),
        }
    }
}
