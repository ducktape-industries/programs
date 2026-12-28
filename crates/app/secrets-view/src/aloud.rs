//! What is told of the secrets as it happens: the one that opened and how the vault holds it, how
//! this device's ask of it stands, an ask that came, and why something was refused.
use view::design::{self, Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::mine::Mine;
use crate::open::{Open, OpenSecret};
use crate::read::{Here, Waiting};
use crate::{Secrets, words};

#[derive(Default)]
pub(crate) struct Aloud {
    refused: Told,
    opened: Told,
    here: Told,
    asked: Told,
    did: Told,
}

fn shared_said(open: &OpenSecret, owner: &str) -> Option<String> {
    if open.may.failed().is_some() {
        return Some(say!(whether_you_can_open_this).to_owned());
    }
    Some(match open.may.ready()? {
        true => design::heard([open.name.clone(), words::from(owner)]),
        false => words::not_shared(&open.name),
    })
}

fn opened_said(open: &OpenSecret) -> Option<String> {
    if let Some(refusal) = open.row.failed() {
        let why = refusal.message.clone();
        return Some(design::heard([
            say!(your_secrets_did_not_read).to_owned(),
            why,
        ]));
    }
    if open.row.ready()?.is_none() {
        return Some(say!(you_have_no_secret_of).to_owned());
    }
    let unread = open
        .value
        .failed()
        .map(|_| say!(where_its_value_stands_did));
    let kept = open.kept().map(|kept| kept.words()).or(unread)?;
    Some(design::heard([open.name.clone(), kept.to_owned()]))
}

fn ask_said(mine: &Mine, id: u64) -> Option<String> {
    let waiting = mine.waiting.ready()?;
    let ask = waiting.iter().find(|waiting| waiting.id == id);
    let said = ask.map_or_else(|| say!(this_ask_is_answered_or).to_owned(), asked_said);
    Some(said)
}

fn asked_said(waiting: &Waiting) -> String {
    let no_value = waiting
        .wants_value
        .then(|| say!(no_value_in_vault).to_owned());
    let said = std::iter::once(words::asked_for(&waiting.name)).chain(no_value);
    design::heard(said.chain([say!(approve_or_decline_it_in).to_owned()]))
}

fn here_said(state: &Here, owner: Option<&str>) -> Said {
    match state {
        Here::WaitsForOwner => Said::polite(words::waits_for(owner)),
        Here::WaitsForValue => Said::polite(words::no_value_yet(owner)),
        Here::Approved => Said::polite(words::coming(owner)),
        Here::Answered(_) => Said::polite(say!(its_value_came_to_this)),
        Here::Declined => Said::polite(say!(declined)),
        Here::Failed(why) => Said::alert(words::failed_here(why)),
    }
}

impl Secrets {
    pub(crate) fn tells(&self, cx: &App) -> Vec<Stateful<Div>> {
        let mine = self.mine.as_ref().map(|mine| mine.get());
        let mine = mine.as_deref();
        let secret = match &self.open {
            Open::Secret(open) => Some(open.get()),
            Open::Ask(_) | Open::Nothing => None,
        };
        let secret = secret.as_deref();
        let name = secret.map(|open| open.name.as_str()).unwrap_or_default();
        let owner = secret.and_then(|open| self.owner_named(open));
        let owner = owner.as_deref();

        let untaken = secret.and_then(|open| open.value.ready()?.untaken.as_deref());
        let refused = self.refused.clone();
        let refused = refused.or(secret.and_then(|open| open.unopened.clone()));
        let refused = refused.or(untaken.map(words::untaken)).map(Said::alert);

        let opened = match &self.open {
            Open::Secret(_) => secret.and_then(|open| match owner {
                Some(owner) => shared_said(open, owner),
                None => opened_said(open),
            }),
            Open::Ask(open) => mine.and_then(|mine| ask_said(mine, open.get().id)),
            Open::Nothing => None,
        };
        let did = secret.and_then(|open| open.did);
        let did = did.map(|(times, words)| Said::polite(words).numbered(times));

        let here = mine.and_then(|mine| mine.here.ready());
        let here = here.zip(secret).map(|(asked, open)| {
            let asked = asked.iter().find(|asked| asked.is_of(open));
            let said = asked.map(|asked| here_said(&asked.state, owner));
            let place = format!("secret-here-told-{name}");
            self.told.here.tells(place, said, cx)
        });
        let asked = mine.and_then(|mine| mine.waiting.ready()).map(|waiting| {
            let newest = waiting.iter().max_by_key(|waiting| waiting.id);
            let said = newest.map(|ask| Said::polite(asked_said(ask)).numbered(ask.id));
            self.told.asked.tells("secrets-asked-told", said, cx)
        });
        let told = &self.told;
        let always = [
            told.refused.tells("secrets-refused-told", refused, cx),
            (told.opened).tells("secrets-opened-told", opened.map(Said::polite), cx),
            told.did.tells(format!("secret-did-told-{name}"), did, cx),
        ];
        always.into_iter().chain(here).chain(asked).collect()
    }
}
