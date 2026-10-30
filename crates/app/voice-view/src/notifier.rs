//! Voice's notifier: each ring that rings the reader, posted as a call notice whose link opens the
//! call in its room answering the ring, and withdrawn once voice says the ring ended.
use std::collections::BTreeSet;

use view::Notifier;
use view::methods::{HostSession, NoticeKind, Notification, NotifyPost, NotifySeen, Session};
use view::prelude::*;
use voice::{Listed, Voice};

pub const RINGS_PAGE: u64 = 16;

/// Voice's notifier.
#[derive(Default)]
pub struct VoiceNotices {
    session: Session,
    posted: BTreeSet<String>,
    settled_at: u64,
}

impl Notifier for VoiceNotices {
    const NAME: &'static str = "Voice";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => {
                notices.session = session;
                notices.read(cx);
            }
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<Voice>>((), |notices, change, cx| match change {
            Ok(_) => notices.read(cx),
            Err(refusal) => log_refused(cx, "voice's changes", &refusal),
        })
        .detach();
        Self::default()
    }
}

fn log_refused(cx: &mut Context<VoiceNotices>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", VoiceNotices::NAME));
}

pub fn tag(ring: &str) -> String {
    format!("ring/{ring}")
}

pub fn notice(listed: &Listed, chain: &str) -> Notification {
    let link = ducklink::mint(chain, voice::PROGRAM, &[&listed.ring.room, &listed.id]);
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
    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let mut rings = Vec::new();
            let mut height = None;
            let mut page = voice::PageRequest::first(RINGS_PAGE);
            loop {
                let asked = voice::ask::Ringing {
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
            |notices, rings: Result<(u64, Vec<Listed>), Error>, cx| match rings {
                Ok((at, _)) if at < notices.settled_at => {}
                Ok((at, rings)) => {
                    notices.settled_at = at;
                    notices.settle(rings, cx);
                }
                Err(refusal) => log_refused(cx, "the rings", &refusal),
            },
        )
        .detach();
    }

    fn settle(&mut self, rings: Vec<Listed>, cx: &mut Context<Self>) {
        let ringing: BTreeSet<String> = rings.iter().map(|listed| listed.id.clone()).collect();
        for listed in &rings {
            let fresh = self.posted.insert(listed.id.clone());
            if fresh {
                let posted = notice(listed, &self.session.chain_id);
                cx.host().notify::<NotifyPost>(posted);
            }
        }
        let ended: Vec<String> = self.posted.difference(&ringing).cloned().collect();
        for id in ended {
            self.posted.remove(&id);
            cx.host().notify::<NotifySeen>(tag(&id));
        }
    }
}
