//! What is told of the accounts to a person who does not see the page: how each write they sent
//! ended, where an account they moved stands now, which login one is, and what a form asks next.
use view::Entity;
use view::prelude::*;

use crate::accounts::Served;
use crate::form::{Asks, Form};
use crate::{Models, login, registered, ui, words};

/// The newest thing a person did on the page, told once it has come to something.
pub(crate) enum News {
    Done(&'static str),
    Moved {
        account: model_contract::Registered,
        was: usize,
    },
    Login(model_contract::Registered),
}

impl Form {
    pub(crate) fn done(&self) -> &'static str {
        match &self.asks {
            Asks::Add(adding) if adding.again.is_some() => "Account updated",
            Asks::Add(_) => "Account added",
            Asks::Rename(..) => "Account renamed",
            Asks::Remove(_) => "Account removed",
        }
    }

    fn tells(&self, served: &Served) -> Option<design::Said> {
        if let Some(problem) = self.refused(served) {
            return Some(design::Said::alert(problem));
        }
        let signs_in = matches!(&self.asks, Asks::Add(adding) if adding.page(served).is_some());
        let waits_for_a_code = signs_in & !self.is_busy(served);
        waits_for_a_code.then(|| design::Said::polite(ui::SIGN_IN))
    }
}

impl Models {
    pub(crate) fn place_of(&self, account: &model_contract::Registered) -> Option<(usize, usize)> {
        let accounts = self.served.accounts().iter();
        let same = accounts.filter(|held| held.account.provider == account.provider);
        let same: Vec<_> = same.map(registered).collect();
        let at = same.iter().position(|held| held == account)?;
        Some((at + 1, same.len()))
    }

    pub(crate) fn tells(&self) -> Option<design::Said> {
        if let Some(form) = self.form.as_ref().map(Entity::get) {
            return form.tells(&self.served);
        }
        let refused = (self.on_rows.iter().rev()).find_map(|row| row.refused.as_ref());
        if let Some(problem) = self.problem.as_ref().or(refused) {
            return Some(design::Said::alert(problem.clone()));
        }
        let said = match self.news.as_ref()? {
            News::Done(word) => (*word).to_owned(),
            News::Login(account) => login::words(self.login_of(account)?),
            News::Moved { account, was } => {
                let (at, of) = self.place_of(account).filter(|(at, _)| at != was)?;
                let title = words::title(self.told(account)?);
                format!("{title} is now {at} of {of}")
            }
        };
        Some(design::Said::polite(said))
    }
}
