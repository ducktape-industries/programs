//! Chat's notifier: the names and rooms read once and again as they move, for the sidebar's
//! `notify.lists`, `notify.folder_lists` and `notify.titles` (`lists.rs`). Chat's notices are
//! sidebar's, from attribution's changes, and where each room was read is the host's (README).
use std::rc::Rc;

use crate::heard::Heard;
use crate::listed::{self, Beside, ChannelInfo, Moved};
use chat_contract::{PageRequest, Principal};
use conversations_contract::view::{Accounts, Names};
use view::Notifier;
use view::prelude::*;

pub(crate) fn reads_key(signer: &str) -> String {
    format!("reads/{signer}")
}

#[derive(Default)]
pub struct ChatNotices {
    session: Session,
    run: u64,
    names: Option<Rc<Names>>,
    accounts: Accounts,
    rooms: Option<Vec<ChannelInfo>>,
    beside: Beside,
    reading: Option<Task<()>>,
    moved: Moved,
    stored: conversations_contract::view::Stored,
    begun: bool,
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
        let rooms = chat_contract::ask::Rooms {
            reader: None,
            page: PageRequest::every(),
            heads: true,
        };
        cx.follow_reads::<chat_contract::Contract>(&[&rooms], |notices, change, cx| match change {
            Ok(change) => notices.chat_changed(Heard::Chat(change.as_ref()), cx),
            Err(refusal) => log_refused(cx, "chat's live heads", &refusal),
        })
        .detach();
        let accounts = identity_contract::ask::List {
            page: identity_contract::PageRequest::every(),
        };
        cx.follow_reads::<identity_contract::Contract>(&[&accounts], |notices, change, cx| {
            match change {
                Ok(change) => notices.identity_moved(change.as_ref(), cx),
                Err(refusal) => log_refused(cx, "identity's live heads", &refusal),
            }
        })
        .detach();
        let renamed = conversations_contract::ask::Renamed {
            page: PageRequest::every(),
        };
        cx.follow_reads::<::conversations_contract::Contract>(
            &[&rooms, &renamed],
            |notices, change, cx| match change {
                Ok(change) => notices.chat_changed(Heard::Talk(change.as_ref()), cx),
                Err(refusal) => log_refused(cx, "conversations' live heads", &refusal),
            },
        )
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
                run: self.run + 1,
                lists: std::mem::take(&mut self.lists).kept(),
                ..Self::default()
            };
        } else if reader_changed {
            self.rooms = None;
            self.beside = Beside::default();
            self.reading = None;
            self.moved = Moved::default();
            self.lists = std::mem::take(&mut self.lists).kept();
            self.lists_moved(cx);
        }
        let begins = self.session.connected && !self.begun;
        if begins {
            self.begun = true;
            self.load_stored(cx);
            self.load_names(cx);
        }
        self.load_rooms(cx);
    }

    fn chat_changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let renamed = conversations_contract::ask::Renamed {
            page: PageRequest::every(),
        };
        if heard.touches(&renamed) {
            self.load_stored(cx);
        }
        let reader = self.reader();
        (self.moved).heard(heard, reader.as_ref(), &self.stored);
        self.load_rooms(cx);
        if self.names.is_none() {
            self.load_names(cx);
        }
    }

    fn load<T: 'static>(
        &self,
        work: impl Future<Output = Result<T, Error>> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let run = self.run;
        cx.land(work, move |notices, answer, cx| {
            if notices.run == run {
                land(notices, answer, cx);
            }
        })
        .detach();
    }

    fn load_stored(&mut self, cx: &mut Context<Self>) {
        let read = crate::queries::stored(cx.host());
        let landed = |notices: &mut Self, read, cx: &mut Context<Self>| match read {
            Ok(stored) => notices.stored = stored,
            Err(refusal) => log_refused(cx, "the renamed programs", &refusal),
        };
        self.load(read, landed, cx);
    }

    fn load_names(&mut self, cx: &mut Context<Self>) {
        self.read_accounts(cx);
    }

    fn identity_moved(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let Some(change) = change else {
            return self.load_names(cx);
        };
        for number in identity_contract::written::accounts(&change.keys) {
            let read = cx.host().query(identity_contract::ask::Get { number });
            self.load(
                read,
                move |notices, read, cx| match read {
                    Ok(account) => {
                        if notices.accounts.put(number, account) {
                            notices.accounts_named(cx);
                        }
                    }
                    Err(refusal) => log_refused(cx, "an account", &refusal),
                },
                cx,
            );
        }
    }

    fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let read = crate::queries::accounts(cx.host(), Some(self.accounts.clone()));
        self.load(read, Self::accounts_landed, cx);
    }

    fn accounts_landed(&mut self, read: Result<Accounts, Error>, cx: &mut Context<Self>) {
        match read {
            Ok(accounts) => self.accounts = accounts,
            Err(refusal) => return self.names_refused(&refusal, cx),
        };
        self.accounts_named(cx);
    }

    fn accounts_named(&mut self, cx: &mut Context<Self>) {
        if self.accounts.unnamed().is_empty() {
            self.names_landed(cx);
        } else {
            self.read_accounts(cx);
        }
    }

    fn names_landed(&mut self, cx: &mut Context<Self>) {
        let names = Rc::new(self.accounts.names());
        if self.names.as_deref() == Some(&*names) {
            return;
        }
        self.names = Some(names);
        self.lists_landed("the names", cx);
    }

    fn names_refused(&mut self, refusal: &Error, cx: &mut Context<Self>) {
        log_refused(cx, "the names", refusal);
        self.lists_refused("the names", refusal, cx);
    }

    fn reader(&self) -> Option<Principal> {
        Principal::writer(self.session.account)
    }

    fn room(&self, id: &str) -> Option<&ChannelInfo> {
        let mut listed = self.rooms.iter().flatten();
        listed
            .find(|info| info.channel.id == id)
            .or_else(|| self.beside.get(id))
    }

    // the rooms the open asks name that the list leaves out
    fn read_beside(&mut self, cx: &mut Context<Self>) {
        let Some(list) = &self.rooms else { return };
        let unread = self.beside.want(list, self.lists.rooms_named());
        if self.moved.ask(unread) {
            self.load_rooms(cx);
        }
    }

    fn load_rooms(&mut self, cx: &mut Context<Self>) {
        let asks = self.session.connected && self.reading.is_none();
        if !asks {
            return;
        }
        let Some(asked) = self.moved.take(self.rooms.as_deref(), &self.beside) else {
            return;
        };
        let read = listed::read(cx.host(), self.reader(), asked.clone());
        self.reading = Some(cx.land(read, move |notices, read, cx| {
            notices.reading = None;
            match read {
                Ok(read) => {
                    let first = notices.rooms.is_none();
                    let rooms = notices.rooms.get_or_insert_default();
                    let moved = listed::landed(rooms, &mut notices.beside, read) || first;
                    notices.rooms_landed(moved, cx);
                    notices.load_rooms(cx);
                }
                Err(refusal) => {
                    notices.moved.put_back(asked);
                    log_refused(cx, "the rooms", &refusal);
                    notices.lists_refused("the rooms", &refusal, cx);
                }
            }
        }));
    }
}

mod lists;
#[cfg(test)]
mod tests;
