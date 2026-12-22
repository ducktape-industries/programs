//! Speech's notifier: each ring that rings a reader (the session's account, or each account
//! `recipient.list` names), posted as a call notice whose link opens the call in its room
//! answering the ring, and withdrawn once speech says the ring ended.
use std::collections::{BTreeMap, BTreeSet};

use speech_contract::Listed;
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
    recipient: Option<u64>,
    session: Session,
    posted: BTreeSet<String>,
    following: Option<(u64, Task<()>)>,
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
        Self::default()
    }
}

fn named(host: Host, recipient: Option<u64>) -> Host {
    match recipient {
        Some(account) => host.for_recipient(account),
        None => host,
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
                    let recipient = session.account.filter(|_| self.fanned);
                    let host = named(cx.host(), recipient);
                    let reader = cx.new(|_| Reader {
                        host,
                        recipient,
                        ..Reader::default()
                    });
                    self.readers.insert(seat, reader.clone());
                    reader
                }
            };
            reader.update(cx, |reader, cx| {
                reader.session = session;
                reader.follow(cx);
            });
        }
    }
}

impl Reader {
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        if (self.following.as_ref()).is_some_and(|(followed, _)| *followed == account) {
            return;
        }
        let recipient = self.recipient;
        let rings = cx.keep(
            move |_, reading| {
                let host = named(reading.host(), recipient);
                async move {
                    let ringing = |after| speech_contract::ask::Ringing {
                        account,
                        page: speech_contract::PageRequest::resume(after, RINGS_PAGE),
                    };
                    host.query_all(ringing).await
                }
            },
            |reader: &mut Self, rings: Result<Vec<Listed>, Error>, cx| match rings {
                Ok(rings) => reader.settle(rings),
                Err(refusal) => log_refused(cx, "the rings", &refusal),
            },
        );
        self.following = Some((account, rings));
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
