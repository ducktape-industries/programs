//! What huddle hands the host's notification centre, decided here and
//! nowhere else: a call ringing the reader, a knock at the door of a call
//! the reader is in, and a call that let the reader in at its door.
//!
//! A ring's title is the caller (`Ada is calling`), its body how many are
//! asked in when more than two, its tag the call (`call/<id>`), its link
//! the call (`duck://<chain>/huddle/call/<id>`, which the view answers at
//! once), its kind [`NoticeKind::Call`] (a carrier rings: a VoIP push on a
//! phone, a banner with Answer and Decline on a desktop), and its end link
//! the call's leave (`duck://<chain>/huddle/call/<id>/leave`, which the view
//! leaves that call by): what a carrier opens when the person ends the
//! answered call from the system's own call screen.
//!
//! A knock is a plain notice ([`NoticeKind::Notice`]: shown and logged,
//! nothing rings) to each person in the call, one per knocker: its title
//! the knocker (`Bo is asking to join`), its body empty, its tag the knock
//! (`knock/<call>/<account>`: a knock answered or run out is withdrawn
//! alone, and never takes a ring's tag down), and its link the call (the
//! view in the room shows the knock with Let in and Turn away).
//!
//! Let in is a plain notice to the knocker, for when their view is not
//! open to join at once (a phone's app put away): its title the call
//! (`You were let into Ada's call`: the call is the caller's, and the
//! program keeps no record of who let them in), its body empty, its tag
//! the call's door (`in/<call>`), and its link the call (the view joins it
//! at once). Turned away or run out, the knocker gets nothing: their open
//! view says so.
//!
//! None of them carries an `until`: each stands until huddle writes its
//! end (answered, declined, withdrawn, ended, or run out by huddle's own
//! scheduled run), and the block that writes it takes the notice down
//! (`notify.seen`).
//!
//! This is huddle's NOTIFIER: the host runs it once per network, whether or
//! not a Huddle pane is open. It asks the program which calls ring the
//! reader ([`huddle::Query::Ringing`]), which knocks wait at the doors of
//! the calls they are in ([`huddle::Query::Doors`]) and which calls let
//! them in ([`huddle::Query::LetIn`]) when it starts and when a block
//! writes a call, a door or an ask of theirs; it reads no clock.
//!
//! What it posted it keeps under `rung/<signer>`: each tag with the chain
//! second it was asked at. One asked again (a new second) is posted again;
//! a run that starts withdraws what an earlier run left up that stands no
//! more.
use std::collections::BTreeMap;

use huddle::{Door, Listed};
use identity::Identity;
use view::prelude::*;
use view::{Notifier, store};

use crate::words;

/// Where the notifier keeps what it posted.
fn rung_key(signer: &str) -> String {
    format!("rung/{signer}")
}

/// Huddle's notifier: who reads, and what it posted.
#[derive(Default)]
pub struct HuddleNotices {
    session: Session,
    /// Moves with every new reader: what lands for an earlier one is dropped.
    run: u64,
    posted: Option<BTreeMap<String, u64>>,
    /// Moves with every ask: an answer to an older ask is dropped, so a
    /// slow one never rings a call a newer one saw stop.
    asked: u64,
}

impl Notifier for HuddleNotices {
    const NAME: &'static str = words::HUDDLE;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        // a block that wrote a call of the reader's, or a door, asks again
        cx.follow::<Changes<huddle::Huddle>>((), |notices, change, cx| match change {
            Ok(change) => {
                let Some(account) = notices.session.account else {
                    return;
                };
                let ringing = huddle::ask::Ringing { account };
                let doors = huddle::ask::Doors { account };
                let let_in = huddle::ask::LetIn { account };
                if change.is_none_or(|change| {
                    change.touches::<huddle::Huddle, _>(&ringing)
                        || change.touches::<huddle::Huddle, _>(&doors)
                        || change.touches::<huddle::Huddle, _>(&let_in)
                }) {
                    notices.ask(cx);
                }
            }
            Err(refusal) => log_refused(cx, "huddle's blocks", &refusal),
        })
        .detach();
        Self::default()
    }
}

fn log_refused(cx: &mut Context<HuddleNotices>, what: &str, refusal: &Error) {
    cx.host().log(format!(
        "{}: {what} refused: {refusal}",
        HuddleNotices::NAME
    ));
}

/// What is to be out now: each notice, by its tag, with the chain second it was asked at.
type Postings = Vec<(String, u64, Notification)>;

impl HuddleNotices {
    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let reader = (&next.signer, &next.chain_id, next.account, next.connected);
        let was = (
            &self.session.signer,
            &self.session.chain_id,
            self.session.account,
            self.session.connected,
        );
        if reader == was {
            self.session = next;
            return;
        }
        // another reader, network or account: nothing known carries over
        *self = Self {
            session: next,
            run: self.run + 1,
            asked: self.asked,
            ..Self::default()
        };
        if !self.session.connected
            || self.session.signer.is_empty()
            || self.session.account.is_none()
        {
            return;
        }
        let kept = store::get::<BTreeMap<String, u64>>(&cx.host(), &rung_key(&self.session.signer));
        let run = self.run;
        cx.land(kept, move |notices, kept, cx| {
            if notices.run != run {
                return;
            }
            let kept = kept.unwrap_or_else(|refusal| {
                log_refused(cx, "what was posted", &refusal);
                None
            });
            notices.posted = Some(kept.unwrap_or_default());
            notices.ask(cx);
        })
        .detach();
    }

    /// What stands for the reader now: the calls ringing them and the
    /// calls that let them in, each with its caller's name, and the knocks
    /// at their doors, each with the knocker's; once what was posted is
    /// read.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let (Some(account), Some(_)) = (self.session.account, &self.posted) else {
            return;
        };
        self.asked += 1;
        let (run, asked) = (self.run, self.asked);
        let postings = postings(cx.host(), account, self.session.chain_id.clone());
        cx.land(postings, move |notices, postings, cx| {
            if (notices.run, notices.asked) != (run, asked) {
                return;
            }
            match postings {
                Ok(postings) => notices.settle(postings, cx),
                Err(refusal) => log_refused(cx, "what stands", &refusal),
            }
        })
        .detach();
    }

    fn settle(&mut self, postings: Postings, cx: &mut Context<Self>) {
        let Some(posted) = &mut self.posted else {
            return;
        };
        let before = posted.clone();
        for (tag, asked_at, notice) in &postings {
            if posted.insert(tag.clone(), *asked_at) != Some(*asked_at) {
                cx.host().notify::<NotifyPost>(notice.clone());
            }
        }
        posted.retain(|tag, _| {
            let stands = postings.iter().any(|(posting, ..)| posting == tag);
            if !stands {
                cx.host().notify::<NotifySeen>(tag.clone());
            }
            stands
        });
        if *posted != before {
            store::set(&cx.host(), &rung_key(&self.session.signer), Some(&*posted));
        }
    }
}

/// The notices to be out for `account` on `chain`: a ring for each call
/// ringing them, a notice for each knock at the doors of the calls they
/// are in and for each call that let them in, each named by identity (the
/// number where it names none).
async fn postings(host: Host, account: u64, chain: String) -> Result<Postings, Error> {
    let mut postings = Vec::new();
    for listed in host.query(huddle::ask::Ringing { account }).await? {
        let Some(asked_at) = asked_at(&listed, account) else {
            continue;
        };
        let caller = name(&host, listed.call.caller).await;
        postings.push((tag(&listed.id), asked_at, notice(&listed, &caller, &chain)));
    }
    for Door { call, waiting } in host.query(huddle::ask::Doors { account }).await? {
        for knocker in waiting {
            let who = name(&host, knocker.account).await;
            postings.push((
                knock_tag(&call, knocker.account),
                knocker.knock.at,
                knock(&call, knocker.account, &who, &chain),
            ));
        }
    }
    for listed in host.query(huddle::ask::LetIn { account }).await? {
        let Some(asked_at) = asked_at(&listed, account) else {
            continue;
        };
        let caller = name(&host, listed.call.caller).await;
        postings.push((
            let_in_tag(&listed.id),
            asked_at,
            let_in(&listed.id, &caller, &chain),
        ));
    }
    Ok(postings)
}

fn asked_at(listed: &Listed, account: u64) -> Option<u64> {
    let invitee = listed
        .call
        .invited
        .iter()
        .find(|invitee| invitee.account == account)?;
    Some(invitee.at)
}

/// What identity calls `account`, or their number.
async fn name(host: &Host, account: u64) -> String {
    let profile = host.ask::<Query<Identity>>(::identity::Query::Profile { number: account });
    match profile.await {
        Ok(::identity::Reply::Profile(Some(profile))) => profile.name,
        _ => words::account(account),
    }
}

/// The tag a call's ring goes under.
pub(crate) fn tag(id: &str) -> String {
    format!("call/{id}")
}

/// The tag `account`'s knock at call `id` goes under.
pub(crate) fn knock_tag(id: &str, account: u64) -> String {
    format!("knock/{id}/{account}")
}

pub(crate) fn notice(listed: &Listed, caller: &str, chain: &str) -> Notification {
    Notification {
        title: words::calling(caller),
        body: words::huddle_with(listed.call.people().count()),
        tag: tag(&listed.id),
        // a notice without a link is one the centre cannot open, not a bad one
        link: ducklink::mint(chain, huddle::PROGRAM, &["call", &listed.id]).unwrap_or_default(),
        kind: NoticeKind::Call,
        end_link: ducklink::mint(chain, huddle::PROGRAM, &["call", &listed.id, "leave"])
            .unwrap_or_default(),
        ..Notification::default()
    }
}

/// The tag a call that let the reader in goes under.
pub(crate) fn let_in_tag(id: &str) -> String {
    format!("in/{id}")
}

pub(crate) fn let_in(id: &str, caller: &str, chain: &str) -> Notification {
    Notification {
        title: words::let_into(caller),
        body: String::new(),
        tag: let_in_tag(id),
        link: ducklink::mint(chain, huddle::PROGRAM, &["call", id]).unwrap_or_default(),
        kind: NoticeKind::Notice,
        end_link: String::new(),
        ..Notification::default()
    }
}

pub(crate) fn knock(id: &str, knocker: u64, who: &str, chain: &str) -> Notification {
    Notification {
        title: words::asking_to_join(who),
        body: String::new(),
        tag: knock_tag(id, knocker),
        link: ducklink::mint(chain, huddle::PROGRAM, &["call", id]).unwrap_or_default(),
        kind: NoticeKind::Notice,
        end_link: String::new(),
        ..Notification::default()
    }
}

#[cfg(test)]
mod tests;
