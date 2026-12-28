//! Why a view has no reader: this network knows no account of this device's key, or the key is not
//! open. It says so where what is the reader's would stand, with the way to Account, where an account is
//! made and a key opened, and says what is to be done first where a control needs a reader.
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
            Nobody::NoAccount => say!(no_account_on_this_network),
            Nobody::Locked => say!(this_devices_key_is_locked),
            Nobody::KeyFailed(_) => say!(this_devices_key_could_not),
        }
    }

    /// What a reader does first to `act`, like "join a channel" (`방에 들어오려면`).
    pub fn before(&self, act: &str) -> String {
        match self {
            Nobody::NoAccount => say!(create_account_to_act, act),
            Nobody::Locked => say!(unlock_this_devices_key_to, act),
            Nobody::KeyFailed(why) => format!("{}: {why}", self.title()),
        }
    }

    pub fn way(&self, cx: &App) -> Option<&'static str> {
        match self {
            Nobody::NoAccount => {
                let takes_there = cx.host().is_at_level(crate::wire::ACCOUNT_STEP_LEVEL);
                takes_there.then(|| say!(create_account))
            }
            Nobody::Locked => Some(say!(unlock)),
            Nobody::KeyFailed(_) => Some(say!(open_account)),
        }
    }

    pub fn line(
        &self,
        id: &str,
        said: impl Into<SharedString>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &App,
    ) -> Stateful<Div> {
        let said: SharedString = said.into();
        let said = div().flex_1().min_w_0().child(said);
        design::standing_line(id.to_owned(), theme)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(said)
            .children(self.to_account(id, ladder, theme, cx))
    }

    fn to_account(
        &self,
        id: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let said = self.way(cx)?;
        let open = |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            cx.host().notify::<HostShow>(Place::Account);
        };
        Some(design::button(
            format!("{id}-account"),
            said,
            ladder,
            theme,
            open,
        ))
    }

    /// In place of `what` a reader would see, like "your quickchats".
    pub fn screen(
        &self,
        id: &str,
        glyph: &str,
        what: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &App,
    ) -> Stateful<Div> {
        let detail = match self {
            Nobody::NoAccount => say!(once_you_have_one_you, what),
            Nobody::Locked => say!(unlock_it_to_see_what, what),
            Nobody::KeyFailed(why) => why.clone(),
        };
        design::empty_state(id.to_owned(), glyph, self.title(), detail, ladder, theme)
            .children(self.to_account(id, ladder, theme, cx))
    }
}
