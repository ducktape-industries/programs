//! What is told of the secrets as it happens: the one that opened, how its value comes to stand here,
//! and why something was refused.
use view::design::{self, Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::open::{Here, OpenSecret};
use crate::{Secrets, value, words};

#[derive(Default)]
pub(crate) struct Aloud {
    refused: Told,
    opened: Told,
    here: Told,
    did: Told,
}

fn opened_said(open: &OpenSecret, owner: Option<&str>) -> Option<String> {
    if let Some(refusal) = open.row.failed() {
        let why = &refusal.message;
        return Some(words::unread(say!(this_secret_did_not_read), why));
    }
    let row = open.row.ready()?;
    let Some(owner) = owner else {
        if row.is_none() {
            return Some(say!(you_have_no_secret_of).to_owned());
        }
        let stands = open.stands.ready()?.as_ref()?;
        let to_change = !stands.to_change().is_nothing();
        let to_change = to_change.then(|| say!(change_it_where_used).to_owned());
        let name = std::iter::once(open.name.clone());
        return Some(design::heard(name.chain(to_change)));
    };
    Some(match row.is_some() & open.may_read()? {
        true => design::heard([open.name.clone(), words::from(owner)]),
        false => words::not_shared(&open.name),
    })
}

fn here_told(here: &Here, owner: Option<&str>) -> Option<Said> {
    let said = value::here_said(here, owner)?;
    Some(match here {
        Here::Refused(_) => Said::alert(said),
        _ => Said::polite(said),
    })
}

impl Secrets {
    pub(crate) fn tells(&self, cx: &App) -> Vec<Stateful<Div>> {
        let secret = self.open.as_ref().map(|open| open.get());
        let secret = secret.as_deref();
        let name = secret.map(|open| open.name.as_str()).unwrap_or_default();
        let owner = secret.and_then(|open| self.owner_named(open));
        let owner = owner.as_deref();

        let refused = self.refused.clone();
        let refused = refused.or(secret.and_then(|open| open.unopened.clone()));
        let refused = refused.map(Said::alert);
        let opened = secret.and_then(|open| opened_said(open, owner));
        let did = secret.and_then(|open| open.did);
        let did = did.map(|(times, words)| Said::polite(words).numbered(times));

        let here = secret.and_then(|open| {
            let may_read = open.may_read()?;
            let here = open.here(&self.entering).filter(|_| may_read)?;
            let place = format!("secret-here-told-{name}");
            Some(self.told.here.tells(place, here_told(&here, owner), cx))
        });
        let told = &self.told;
        let always = [
            told.refused.tells("secrets-refused-told", refused, cx),
            (told.opened).tells("secrets-opened-told", opened.map(Said::polite), cx),
            told.did.tells(format!("secret-did-told-{name}"), did, cx),
        ];
        always.into_iter().chain(here).collect()
    }
}
