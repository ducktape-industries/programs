//! What a link to AI accounts names and the form it opens: `<provider>`, the form that adds an account of it;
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
        self.nowhere = None;
        self.linked = Linked::of(route);
        self.open_linked(cx);
        cx.notify();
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
        match linked.account.is_some() {
            true => self.open_account(linked, cx),
            false => self.open_provider(linked, cx),
        }
    }

    /// The form says itself why it can add nothing where no node offers a provider.
    fn open_provider(&mut self, linked: Linked, cx: &mut Context<Self>) {
        let is_being_read = matches!(
            &*self.served.model_nodes,
            Loadable::Idle | Loadable::Loading(_)
        );
        if is_being_read {
            self.linked = Some(linked);
            return;
        }
        let providers = self.served.providers();
        let mut offered = providers.iter().map(|offered| &offered.provider);
        let is_unknown = !providers.is_empty() && !offered.any(|one| *one == linked.provider);
        if is_unknown {
            return self.leads_nowhere(&linked, cx);
        }
        let chosen = Chosen {
            provider: linked.provider,
            ..Chosen::default()
        };
        let adding = Adding {
            chosen,
            ..Adding::default()
        };
        self.open_form(Asks::Add(Box::new(adding)), cx);
    }

    fn open_account(&mut self, linked: Linked, cx: &mut Context<Self>) {
        let is_read =
            self.served.held.ready().is_some() && self.served.model_nodes.ready().is_some();
        if !is_read {
            self.linked = Some(linked);
            return;
        }
        let mut held = self.served.accounts().iter();
        let named = held.find(|told| {
            let account = &told.account;
            (&account.provider, Some(&account.name)) == (&linked.provider, linked.account.as_ref())
        });
        let Some(told) = named else {
            return self.leads_nowhere(&linked, cx);
        };
        if self.me.is_none() {
            self.linked = Some(linked);
            return;
        }
        let account = self.puts_back(told).then(|| told.account.clone());
        if !self.sifted.holds(told) {
            self.sifted.show_all();
        }
        if let Some(account) = account {
            self.sign_in_again(account, cx);
        }
    }

    fn leads_nowhere(&mut self, linked: &Linked, cx: &mut Context<Self>) {
        let route = std::iter::once(&linked.provider).chain(&linked.account);
        let route: Vec<&str> = route.map(String::as_str).collect();
        self.nowhere = Some(route.join("/"));
        cx.notify();
    }
}
