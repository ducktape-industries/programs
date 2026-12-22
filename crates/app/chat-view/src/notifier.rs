//! Chat's notifier: the names and rooms, followed for the sidebar's
//! `notify.lists`, `notify.folder_lists` and `notify.titles` (`lists.rs`). Chat's notices are
//! sidebar's, from attribution's changes, and where each room was read is the host's (README).
use std::rc::Rc;

use crate::ChannelInfo;
use chat_contract::Principal;
use conversations_contract::view::Names;
use view::Notifier;
use view::prelude::*;

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    names: Option<Rc<Names>>,
    roster: Reread<crate::queries::Accounts>,
    rooms: Reread<Vec<ChannelInfo>>,
    lists: lists::Lists,
}

impl Notifier for ChatNotices {
    const NAME: &'static str = "Chat";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Chain,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        Self::follow_list_asks(cx);
        Self::default()
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ChatNotices::NAME));
}

impl ChatNotices {
    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let network_changed = next.chain_id != self.session.chain_id;
        let reader_changed =
            (&next.signer, next.account) != (&self.session.signer, self.session.account);
        self.session = next.clone();
        if network_changed {
            *self = Self {
                session: next,
                lists: std::mem::take(&mut self.lists).kept(),
                ..Self::default()
            };
        } else if reader_changed {
            self.rooms = Reread::default();
            self.lists = std::mem::take(&mut self.lists).kept();
            self.lists_moved(cx);
        }
        if !self.session.connected {
            return;
        }
        if self.roster.rests() {
            self.read_roster(cx);
        }
        if self.rooms.rests() {
            self.read_rooms(cx);
        }
    }

    pub(crate) fn reader(&self) -> Option<Principal> {
        Principal::writer(self.session.account)
    }

    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |notices| &mut notices.roster,
            |_, reading| crate::queries::named_accounts(reading.host()),
            Self::read_roster,
            Self::roster_landed,
        );
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.roster.failed().or(self.roster.refused()) {
            log_refused(cx, "the names", refusal);
        }
        if let Some(roster) = self.roster.ready() {
            let names = Names::from_accounts(roster.accounts.iter().cloned());
            let names = names.with_links(&roster.linked);
            if self.names.as_deref() == Some(&names) {
                return;
            }
            self.names = Some(Rc::new(names));
        }
        self.lists_moved(cx);
    }

    fn read_rooms(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |notices| &mut notices.rooms,
            |notices, reading| crate::queries::channels(reading.host(), notices.reader()),
            Self::read_rooms,
            |notices, cx| {
                if let Some(refusal) = notices.rooms.failed().or(notices.rooms.refused()) {
                    log_refused(cx, "the rooms", refusal);
                }
                notices.lists_moved(cx);
            },
        );
    }
}

mod lists;
#[cfg(test)]
mod tests;
