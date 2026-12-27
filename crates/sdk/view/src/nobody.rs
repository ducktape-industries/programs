//! Why a view has no reader: this network knows no account of this device's key, or the key is not
//! open. It says so where what is the reader's would stand, with the way to Account where the key is
//! opened there, and says what is to be done first where a control needs a reader.
use crate::design::{self, Ladder};
use crate::methods::{HostShow, KeyState, Place};
use crate::prelude::*;
use crate::{Div, Stateful, particle};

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
            Nobody::NoAccount => says!(
                "No account on this network",
                "이 네트워크에 계정이 없습니다"
            ),
            Nobody::Locked => says!(
                "This device's key is locked",
                "이 기기의 키가 잠겨 있습니다"
            ),
            Nobody::KeyFailed(_) => says!(
                "This device's key could not be opened",
                "이 기기의 키를 열지 못했습니다"
            ),
        }
    }

    /// What a reader does first to `act`, like "join a channel" (`방에 들어오려면`).
    pub fn before(&self, act: &str) -> String {
        match self {
            Nobody::NoAccount => says!(
                format!("Create an account to {act}"),
                format!("{act} 계정을 만드세요")
            ),
            Nobody::Locked => says!(
                format!("Unlock this device's key to {act}"),
                format!("{act} 이 기기의 키 잠금을 해제하세요")
            ),
            Nobody::KeyFailed(why) => format!("{}: {why}", self.title()),
        }
    }

    /// What the way to Account is called where the key is opened there. The host brings Account up only where a key is here, so a reader with no account has no way
    /// to it but the app's own.
    pub fn way(&self) -> Option<&'static str> {
        match self {
            Nobody::NoAccount => None,
            Nobody::Locked => Some(says!("Unlock", "잠금 해제")),
            Nobody::KeyFailed(_) => Some(says!("Open Account", "계정 열기")),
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
            Nobody::NoAccount => says!(
                format!("Once you have one, you see {what} here."),
                format!("계정을 만들면 여기에 {} 나옵니다.", particle::subject(what))
            ),
            Nobody::Locked => says!(
                format!("Unlock it to see {what}."),
                format!("잠금을 해제하면 {} 볼 수 있습니다.", particle::object(what))
            ),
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
