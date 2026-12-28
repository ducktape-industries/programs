//! What a link to Models names and the form it opens: `<provider>`, the form that adds an account of it;
//! `<provider>/<name>`, that account's sign-in or key, for the reader who may put it back in use.
use view::prelude::*;

use crate::Models;
use crate::accounts::{Adding, Chosen};
use crate::form::{Asks, Form};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Linked {
    provider: String,
    account: Option<String>,
}

impl Linked {
    fn of(route: &str) -> Option<Linked> {
        let mut path = route.split('/').filter(|part| !part.is_empty());
        Some(Linked {
            provider: path.next()?.to_owned(),
            account: path.next().map(str::to_owned),
        })
    }

    fn is_asked_in(&self, form: &Form) -> bool {
        let Asks::Add(adding) = &form.asks else {
            return false;
        };
        match (&self.account, &adding.again) {
            (Some(name), Some(again)) => (&again.provider, &again.name) == (&self.provider, name),
            (None, None) => adding.chosen.provider == self.provider,
            _ => false,
        }
    }
}

impl Models {
    pub(crate) fn led_to(&mut self, route: &str, cx: &mut Context<Self>) {
        self.linked = Linked::of(route);
        self.open_linked(cx);
    }

    /// Opens what the link names once that is read: an account's form takes whose it is and the ways its
    /// provider offers. An account that needs nothing of the reader opens none, and its row says how it stands.
    pub(crate) fn open_linked(&mut self, cx: &mut Context<Self>) {
        let Some(linked) = self.linked.take() else {
            return;
        };
        let is_open = (self.form.as_ref()).is_some_and(|form| linked.is_asked_in(&form.get()));
        if is_open {
            return;
        }
        let Some(name) = &linked.account else {
            let chosen = Chosen {
                provider: linked.provider,
                ..Chosen::default()
            };
            let adding = Adding {
                chosen,
                ..Adding::default()
            };
            return self.open_form(Asks::Add(Box::new(adding)), cx);
        };
        let accounts_are_read = self.me.is_some() && self.served.held.ready().is_some();
        if !accounts_are_read || self.served.model_nodes.ready().is_none() {
            self.linked = Some(linked);
            return;
        }
        let mut held = self.served.accounts().iter();
        let named = held
            .find(|told| (&told.account.provider, &told.account.name) == (&linked.provider, name));
        let account = named.filter(|told| self.puts_back(told));
        if let Some(account) = account.map(|told| told.account.clone()) {
            self.sign_in_again(account, cx);
        }
    }
}
