//! The dialog that tells whoever runs the network of an account, opened by a link of its own
//! (`messaging_trait::link::report_account`). It stands on the screen alone, and as it closes the account it was
//! about is opened again.
use trust_view::{About, Asking, Someone, Trust};
use view::accounts::Read;
use view::prelude::*;

use crate::Conversation;

/// The account a link asked to report, and whether the dialog was opened for it.
#[derive(Default)]
pub(crate) struct Reporting {
    account: Option<u64>,
    is_asked: bool,
}

pub(crate) fn routed(route: &str) -> Option<u64> {
    let path: Vec<&str> = route.split('/').collect();
    conversations_contract::link::account_reported(&path)
}

impl Conversation {
    pub(crate) fn is_reporting(&self) -> bool {
        self.reporting.account.is_some()
    }

    pub(crate) fn begin_reporting(&mut self, account: u64, cx: &mut Context<Self>) {
        self.unfollow_room();
        self.room = None;
        self.reports = Default::default();
        self.saved_page = Default::default();
        self.reporting = Reporting {
            account: Some(account),
            is_asked: false,
        };
        cx.notify();
    }

    /// Another link takes the screen: the dialog goes, and the account is not opened again.
    pub(crate) fn leave_reporting(&mut self, cx: &mut Context<Self>) {
        if self.is_reporting() {
            self.reporting = Reporting::default();
            self.trust_held().update(cx, Trust::leave);
        }
    }

    pub(crate) fn settle_reporting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.reporting.account else {
            return;
        };
        if self.reporting.is_asked {
            let is_open = self.trust_held().get().is_open();
            if !is_open {
                self.reporting = Reporting::default();
                self.open_link(account.to_string(), cx);
            }
            return;
        }
        let name = match self.names().read(account) {
            Read::Coming if self.accounts.refused().is_none() => return,
            Read::Coming | Read::Is(_) | Read::Nobody => self.called(account),
        };
        self.reporting.is_asked = true;
        let asking = Asking::Report(About::Account(Someone { account, name }));
        let trust = self.trust_held().clone();
        trust.update(cx, |trust, cx| trust.ask(asking, window, cx));
    }
}
