//! Speech's notifier: each ring that rings a reader (the session's account, or each account
//! `recipient.list` names), posted as a call notice whose link opens the call in its room
//! answering the ring, and withdrawn once speech says the ring ended.
use std::collections::{BTreeMap, BTreeSet};

use speech_contract::{Contract as Speech, Listed};
use view::methods::{
    HostSession, NoticeKind, Notification, NotifyPost, NotifySeen, RecipientList, Session, refusal,
};
use view::prelude::*;
use view::{Entity, Notifier};

pub const RINGS_PAGE: u64 = 16;

/// Speech's notifier: a reader for each account it tells.
#[derive(Default)]
pub struct VoiceNotices {
    fanned: bool,
    readers: BTreeMap<(String, Option<u64>), Entity<Reader>>,
}

/// One account's rings and what was posted of them.
#[derive(Default)]
pub struct Reader {
    host: Host,
    session: Session,
    posted: BTreeSet<String>,
    settled_at: u64,
}

impl Notifier for VoiceNotices {
    const NAME: &'static str = "Speech";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Recipient,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) if !notices.fanned => notices.seat(vec![session], cx),
            Ok(_) => {}
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<RecipientList>((), |notices, recipients, cx| match recipients {
            Ok(recipients) => {
                if !notices.fanned {
                    notices.fanned = true;
                    notices.readers.clear();
                }
                let recipients = (recipients.into_iter())
                    .filter(|recipient| recipient.account.is_some())
                    .collect();
                notices.seat(recipients, cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the recipients", &refused),
        })
        .detach();
        let ringing = speech_contract::ask::Ringing {
            account: 0,
            page: speech_contract::PageRequest::first(RINGS_PAGE),
        };
        cx.follow_reads::<Speech>(&[&ringing], |notices, change, cx| match change {
            Ok(change) => {
                let change = change.as_ref();
                for reader in notices.readers.values() {
                    reader.update(cx, |reader, cx| {
                        if reader.rung(change) {
                            reader.read(cx);
                        }
                    });
                }
            }
            Err(refusal) => log_refused(cx, "speech's changes", &refusal),
        })
        .detach();
        Self::default()
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", VoiceNotices::NAME));
}

pub fn tag(ring: &str) -> String {
    format!("ring/{ring}")
}

pub fn notice(listed: &Listed, chain: &str) -> Notification {
    let link = ducklink::mint(
        chain,
        speech_contract::PROGRAM,
        &[&listed.ring.room, &listed.id],
    );
    Notification {
        title: format!("Account {} is calling", listed.ring.by),
        body: listed.ring.reason.clone(),
        tag: tag(&listed.id),
        link: link.unwrap_or_default(),
        kind: NoticeKind::Call,
        until: 0,
        end_link: String::new(),
        ..Notification::default()
    }
}

impl VoiceNotices {
    fn seat(&mut self, sessions: Vec<Session>, cx: &mut Context<Self>) {
        let wanted: BTreeMap<(String, Option<u64>), Session> = sessions
            .into_iter()
            .map(|session| ((session.signer.clone(), session.account), session))
            .collect();
        self.readers.retain(|seat, _| wanted.contains_key(seat));
        for (seat, session) in wanted {
            let reader = match self.readers.get(&seat) {
                Some(reader) => reader.clone(),
                None => {
                    let host = match (self.fanned, session.account) {
                        (true, Some(account)) => cx.host().for_recipient(account),
                        _ => cx.host(),
                    };
                    let reader = cx.new(|_| Reader {
                        host,
                        ..Reader::default()
                    });
                    self.readers.insert(seat, reader.clone());
                    reader
                }
            };
            reader.update(cx, |reader, cx| {
                reader.session = session;
                reader.read(cx);
            });
        }
    }
}

impl Reader {
    fn rung(&self, change: Option<&Change>) -> bool {
        let Some(account) = self.session.account else {
            return false;
        };
        let asked = speech_contract::ask::Ringing {
            account,
            page: speech_contract::PageRequest::first(RINGS_PAGE),
        };
        change.is_none_or(|change| change.touches::<Speech, _>(&asked))
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let host = self.host.clone();
        let reading = async move {
            let mut rings = Vec::new();
            let mut height = None;
            let mut page = speech_contract::PageRequest::first(RINGS_PAGE);
            loop {
                let asked = speech_contract::ask::Ringing {
                    account,
                    page: page.clone(),
                };
                let read = host.query(asked).await?;
                let at = *height.get_or_insert(read.height);
                rings.extend(read.items);
                let Some(next) = read.next else {
                    return Ok((at, rings));
                };
                page.after = Some(next);
            }
        };
        cx.land(
            reading,
            |reader, rings: Result<(u64, Vec<Listed>), Error>, cx| match rings {
                Ok((at, _)) if at < reader.settled_at => {}
                Ok((at, rings)) => {
                    reader.settled_at = at;
                    reader.settle(rings);
                }
                Err(refusal) => log_refused(cx, "the rings", &refusal),
            },
        )
        .detach();
    }

    fn settle(&mut self, rings: Vec<Listed>) {
        let ringing: BTreeSet<String> = rings.iter().map(|listed| listed.id.clone()).collect();
        for listed in &rings {
            let fresh = self.posted.insert(listed.id.clone());
            if fresh {
                let posted = notice(listed, &self.session.chain_id);
                self.host.notify::<NotifyPost>(posted);
            }
        }
        let ended: Vec<String> = self.posted.difference(&ringing).cloned().collect();
        for id in ended {
            self.posted.remove(&id);
            self.host.notify::<NotifySeen>(tag(&id));
        }
    }
}
