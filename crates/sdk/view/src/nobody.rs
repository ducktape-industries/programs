//! Why a view has no reader: this network knows no account of this device's key, or the key is not
//! open. It says so where what is the reader's would stand, with the way to Account where the key is
//! opened there, and says what is to be done first where a control needs a reader.
use crate::design::{self, Ladder};
use crate::methods::{HostShow, KeyState, Place};
use crate::prelude::*;
use crate::{Div, Stateful};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nobody {
    NoAccount,
    Locked,
    KeyFailed(String),
}

impl Nobody {
    /// None while a reader is here, and until the app has said which network, account and key.
    pub fn of(chain_id: &str, account: Option<u64>, key: Option<&KeyState>) -> Option<Nobody> {
        if chain_id.is_empty() | account.is_some() {
            return None;
        }
        match key? {
            KeyState::Opening => None,
            KeyState::Open(_) | KeyState::Absent => Some(Nobody::NoAccount),
            KeyState::Closed | KeyState::Password | KeyState::Locked => Some(Nobody::Locked),
            KeyState::Failed(why) => Some(Nobody::KeyFailed(why.clone())),
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Nobody::NoAccount => "No account on this network",
            Nobody::Locked => "This device's key is locked",
            Nobody::KeyFailed(_) => "This device's key could not be opened",
        }
    }

    /// What a reader does first to `act`, like "join a channel".
    pub fn before(&self, act: &str) -> String {
        match self {
            Nobody::NoAccount => format!("Create an account to {act}"),
            Nobody::Locked => format!("Unlock this device's key to {act}"),
            Nobody::KeyFailed(why) => format!("{}: {why}", self.title()),
        }
    }

    /// What the way to Account is called where the key is opened there. The host brings Account up only where a key is here, so a reader with no account has no way
    /// to it but the app's own.
    pub fn way(&self) -> Option<&'static str> {
        match self {
            Nobody::NoAccount => None,
            Nobody::Locked => Some("Unlock"),
            Nobody::KeyFailed(_) => Some("Open Account"),
        }
    }

    /// In place of `what` a reader would see, like "your quickchats".
    pub fn screen(
        &self,
        id: &str,
        glyph: &str,
        what: &str,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Stateful<Div> {
        let detail = match self {
            Nobody::NoAccount => format!("Once you have one, you see {what} here."),
            Nobody::Locked => format!("Unlock it to see {what}."),
            Nobody::KeyFailed(why) => why.clone(),
        };
        let way = self.way().map(|said| {
            let open = |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                cx.host().notify::<HostShow>(Place::Account);
            };
            design::button(format!("{id}-account"), said, ladder, theme, open)
        });
        design::empty_state(id.to_owned(), glyph, self.title(), detail, ladder, theme).children(way)
    }
}
