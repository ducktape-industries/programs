//! Conversations' notifier: how far this person read, one record for all of their devices. The
//! notifications role keeps it, a row a name, sealed by the key the account's devices share. This
//! hands the host what the record holds past what it took in, and seals what the host read further.
use std::rc::Rc;

use files_contract::ask::{FolderGrant, ProgramPersonalOf};
use files_contract::delivery::State;
use files_sealed::settings::custody::{self, Device};
use files_sealed::settings::envelope::Keys;
use files_sealed::settings::{Row, Seat, Unopened};
use notifications_contract::{KeptRead, PageRequest, PageResponse, ask::Reads};
use view::methods::{
    HostSession, ReadMark, ReadsOwed, ReadsTaken, SealedMark, TakeReads, TellReads, WatchReadsOwed,
    refusal,
};
use view::prelude::*;
use view::{Notifier, Standing, View, wire};

use crate::Conversation;
use crate::kept::PROGRAM;

#[cfg(test)]
pub(crate) mod tests;

/// One reader's record as this device follows it, and the one step under way.
#[derive(Default)]
pub struct AccountReads {
    seat: Option<Seat>,
    folder: Option<State>,
    keys: Option<Rc<Keys>>,
    owed: Option<ReadsOwed>,
    page: Vec<KeptRead>,
    caught_up: bool,
    holds_newest_key: bool,
    heard: u64,
    refused_knowing: Option<u64>,
    step: Option<Task<()>>,
    owing: Option<Task<()>>,
    follows_folder: Option<Standing>,
    follows_grant: Option<Standing>,
    follows_record: Option<Standing>,
}

impl Notifier for AccountReads {
    const NAME: &'static str = <Conversation as View>::NAME;
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Store];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |reads, session, cx| match session {
            Ok(session) => reads.session_moved(&session, cx),
            Err(refused) => log(cx, "the session", &refused),
        })
        .detach();
        Self::default()
    }
}

impl AccountReads {
    fn session_moved(&mut self, session: &Session, cx: &mut Context<Self>) {
        if !session.connected {
            return;
        }
        let seat = Seat::of(session);
        if seat == self.seat {
            return self.heard(cx);
        }
        *self = Self {
            seat,
            ..Self::default()
        };
        let Some(seat) = &self.seat else {
            return;
        };
        self.follows_folder = Some(cx.watch(folder_of(seat), Self::folder_moved));
        self.owing = Some(
            cx.follow_then::<WatchReadsOwed>((), Self::owed_moved, |reads, _, _| {
                *reads = Self::default()
            }),
        );
    }

    fn folder_moved(&mut self, folder: Result<Option<State>, Error>, cx: &mut Context<Self>) {
        match folder {
            Ok(folder) => self.stands_on(folder, cx),
            Err(refused) => log(cx, "the folder its key is kept by", &refused),
        }
    }

    fn stands_on(&mut self, folder: Option<State>, cx: &mut Context<Self>) {
        self.folder = folder;
        self.keys = None;
        self.holds_newest_key = false;
        self.step = None;
        self.heard(cx);
    }

    fn owed_moved(&mut self, owed: Result<ReadsOwed, Error>, cx: &mut Context<Self>) {
        match owed {
            Ok(owed) => {
                let starts_at = self.owed.is_none().then_some(owed.taken);
                self.owed = Some(owed);
                if let Some(taken) = starts_at {
                    self.follow_record(taken, cx);
                }
                self.heard(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log(cx, "what this device read", &refused),
        }
    }

    fn follow_record(&mut self, after: u64, cx: &mut Context<Self>) {
        let Some(seat) = &self.seat else {
            return;
        };
        let record = Reads {
            account: seat.account,
            after,
            page: PageRequest::default(),
        };
        self.page.clear();
        self.caught_up = false;
        self.follows_record = Some(cx.watch(record, Self::record_moved));
    }

    fn record_moved(
        &mut self,
        page: Result<PageResponse<KeptRead>, Error>,
        cx: &mut Context<Self>,
    ) {
        match page {
            Ok(page) => {
                self.caught_up = page.items.is_empty();
                self.page = page.items;
                self.holds_newest_key = false;
                self.heard(cx);
            }
            Err(refused) => log(cx, "the account's record", &refused),
        }
    }

    fn heard(&mut self, cx: &mut Context<Self>) {
        self.heard += 1;
        self.go_on(cx);
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        let nothing_new = self.refused_knowing == Some(self.heard);
        let rests = nothing_new || self.step.is_some();
        if rests {
            return;
        }
        let Some(keys) = self.keys.clone() else {
            return self.open(cx);
        };
        if !self.page.is_empty() {
            return self.take_in(&keys, cx);
        }
        let owed = self.owed.iter().flat_map(|owed| owed.marks.iter());
        let marks: Vec<ReadMark> = owed.cloned().collect();
        let tells = self.caught_up && !keys.is_shared_with_the_gone() && !marks.is_empty();
        if tells {
            self.tell(keys, marks, cx);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let (Some(seat), Some(folder)) = (self.seat.clone(), self.folder.clone()) else {
            return;
        };
        let (host, knew) = (cx.host(), self.heard);
        let opening = async move {
            let device = Device::of(&host, seat).await?;
            custody::held(&host, &device, PROGRAM, folder).await
        };
        self.step = Some(cx.land(opening, move |reads, keys, cx| {
            reads.step = None;
            match keys {
                Ok(Some(keys)) => {
                    reads.follows_grant = None;
                    reads.keys = Some(Rc::new(keys));
                }
                Ok(None) => {
                    reads.refused_knowing = Some(knew);
                    reads.hear_the_key_come(cx);
                }
                Err(refused) => {
                    reads.refused_knowing = Some(knew);
                    log(cx, "this device's key", &refused);
                }
            }
            reads.go_on(cx);
        }));
    }

    fn hear_the_key_come(&mut self, cx: &mut Context<Self>) {
        let (Some(seat), Some(folder)) = (&self.seat, &self.folder) else {
            return;
        };
        let grant = || FolderGrant {
            path: folder.folder.clone(),
            epoch: folder.personal.epoch,
            signer: seat.signer.clone(),
        };
        let follows = (self.follows_grant.as_ref()).is_some_and(|held| held.asks(grant()));
        if follows {
            return;
        }
        self.follows_grant = Some(cx.watch(grant(), |reads: &mut Self, grant, cx| {
            if let Ok(Some(_)) = grant {
                reads.heard(cx);
            }
        }));
    }

    fn take_in(&mut self, keys: &Keys, cx: &mut Context<Self>) {
        let mut marks = Vec::new();
        let mut taken = None;
        for KeptRead { at, read } in &self.page {
            let row = Row {
                id: read.place,
                sealed: read.sealed.clone(),
            };
            let opened = keys.open_row(&row);
            let waits_for_its_key = opened == Err(Unopened::Newer) && !self.holds_newest_key;
            if waits_for_its_key {
                break;
            }
            let mark = (opened.ok()).and_then(|said| wire::decode::<ReadMark>(&said).ok());
            if mark.is_none() {
                let name = Self::NAME;
                cx.host().log(format!(
                    "{name}: read {at} says nothing a device of theirs sealed"
                ));
            }
            marks.extend(mark);
            taken = Some(*at);
        }
        let knew = self.heard;
        let Some(through) = taken else {
            return self.ask_for_the_newest_key(cx);
        };
        let taking = cx.host().ask::<TakeReads>(ReadsTaken { through, marks });
        self.step = Some(cx.land(taking, move |reads, taken, cx| {
            reads.step = None;
            match taken {
                Ok(()) => reads.follow_record(through, cx),
                Err(refused) => {
                    reads.refused_knowing = Some(knew);
                    log(cx, "taking in the account's reads", &refused);
                }
            }
            reads.go_on(cx);
        }));
    }

    fn ask_for_the_newest_key(&mut self, cx: &mut Context<Self>) {
        let Some(seat) = &self.seat else {
            return;
        };
        let (host, folder, knew) = (cx.host(), folder_of(seat), self.heard);
        let asking = async move { host.query(folder).await };
        self.step = Some(cx.land(asking, move |reads, folder, cx| {
            reads.step = None;
            match folder {
                Ok(folder) if folder == reads.folder => {
                    let nothing_came_since = reads.heard == knew;
                    reads.holds_newest_key = nothing_came_since;
                }
                Ok(folder) => return reads.stands_on(folder, cx),
                Err(refused) => {
                    reads.refused_knowing = Some(knew);
                    log(cx, "the folder its key is kept by", &refused);
                }
            }
            reads.go_on(cx);
        }));
    }

    fn tell(&mut self, keys: Rc<Keys>, marks: Vec<ReadMark>, cx: &mut Context<Self>) {
        let (host, knew) = (cx.host(), self.heard);
        let told = marks.clone();
        let telling = async move {
            let rows = marks
                .iter()
                .map(|mark| (name_every_device_gives(mark), wire::encode(mark)))
                .collect();
            let rows = custody::seal_rows(&host, &keys, rows).await?;
            let sealed = marks.into_iter().zip(rows);
            let sealed = sealed.map(|(mark, row)| SealedMark {
                mark,
                place: row.id,
                sealed: row.sealed,
            });
            host.ask::<TellReads>(sealed.collect()).await
        };
        self.step = Some(cx.land(telling, move |reads, told_any, cx| {
            reads.step = None;
            match told_any {
                Ok(told_any) => {
                    if let Some(owed) = &mut reads.owed {
                        owed.marks.retain(|mark| !told.contains(mark));
                    }
                    reads.caught_up &= !told_any;
                }
                Err(refused) => {
                    reads.refused_knowing = Some(knew);
                    if refused.code != program::code::STALE {
                        log(cx, "telling what this device read", &refused);
                    }
                }
            }
            reads.go_on(cx);
        }));
    }
}

fn folder_of(seat: &Seat) -> ProgramPersonalOf {
    ProgramPersonalOf {
        account: seat.account,
        program: PROGRAM.to_owned(),
    }
}

fn named(parts: &impl borsh::BorshSerialize) -> Vec<u8> {
    borsh::to_vec(parts).unwrap_or_default()
}

fn name_every_device_gives(mark: &ReadMark) -> Vec<u8> {
    match mark {
        ReadMark::Conversation(place) => named(&("conversation", &place.conversation)),
        ReadMark::Item { program, item, .. } => named(&("item", program, item)),
        ReadMark::Notice { program, tag, .. } => named(&("notice", program, tag)),
        ReadMark::Everything { .. } => named(&"everything"),
    }
}

fn log(cx: &mut Context<AccountReads>, what: &str, refused: &Error) {
    let name = AccountReads::NAME;
    cx.host().log(format!("{name}: {what} refused: {refused}"));
}
