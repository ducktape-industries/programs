//! The talk a person has going with an agent. The network keeps which one that is, so every device of
//! theirs opens on the same: what they type to that agent goes on in it until they renew, and the next
//! words begin another.
use quickchat_contract::{Op, QuickchatId};
use view::Ended;
use view::design::Ladder;
use view::prelude::*;

use crate::circle::Front;
use crate::{Quickchats, Shown};

#[derive(Default)]
pub(crate) struct Going {
    /// The agent it was read for last, and the talk with it where one goes on.
    read: Reread<(u64, Option<Shown>)>,
    /// The talk whose renewal went out, for good once the network took it.
    renewing: Option<QuickchatId>,
}

impl Going {
    /// Where the next words to `agent` go; nothing until that was read. A talk that cannot be read is as
    /// none: words sent from the empty field still go on in it.
    pub(crate) fn with(&self, agent: u64) -> Option<Front> {
        let read = self.read.ready().filter(|(with, _)| *with == agent);
        let is_refused = self.read.failed().or(self.read.refused()).is_some();
        match read {
            Some((_, Some(going))) => Some(Front::Talk(going.id)),
            Some((_, None)) => Some(Front::Question),
            None => is_refused.then_some(Front::Question),
        }
    }

    pub(crate) fn talk(&self, quickchat: QuickchatId) -> Option<&Shown> {
        let (_, going) = self.read.ready()?;
        going.as_ref().filter(|shown| shown.id == quickchat)
    }

    pub(crate) fn is_renewing(&self, quickchat: QuickchatId) -> bool {
        self.renewing == Some(quickchat)
    }
}

impl Quickchats {
    pub(crate) fn follow_going(&mut self, agent: Option<u64>, cx: &mut Context<Self>) {
        let Some((account, agent)) = self.account.zip(agent) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.going.read,
            quickchat_contract::ask::Going { account, agent },
            move |going| (agent, going.map(Shown::of)),
            |_, _| {},
        );
    }

    /// What ends the talk, where it is the one going on with its agent. One that nothing was said in yet
    /// has it too: whether anything was is the conversation's to know, and to end it loses nothing.
    pub(crate) fn renews(
        &self,
        quickchat: QuickchatId,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let talk = self.going.talk(quickchat)?.clone();
        let renew = cx.listener(move |view: &mut Quickchats, _: &ClickEvent, _, cx| {
            view.renew(talk.clone(), cx)
        });
        let renew = design::button("quickchat-renew", say!(renew), ladder, theme, renew)
            .kind(design::Kind::Quiet)
            .small()
            .busy(self.going.is_renewing(quickchat));
        Some(div().flex_none().child(renew).into_any_element())
    }

    fn renew(&mut self, talk: Shown, cx: &mut Context<Self>) {
        self.going.renewing = Some(talk.id);
        self.told = None;
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let op = Op::Renew { quickchat: talk.id };
            let answer = host.ask::<Submit<quickchat_contract::Contract>>(op).await;
            let ended = host.ended(quickchat_contract::PROGRAM, answer).await;
            let _ = this.update(cx, |view, cx| view.renewed(&talk, &ended, cx));
        })
        .detach();
        cx.notify();
    }

    /// Whoever renewed asks the same agent next, whichever they asked before they came to that talk.
    fn renewed(&mut self, talk: &Shown, ended: &Ended, cx: &mut Context<Self>) {
        if !self.going.is_renewing(talk.id) {
            return;
        }
        if let Some(why) = design::ended(ended) {
            self.going.renewing = None;
            self.told = Some(why);
            self.holds_what_they_wrote = false;
            return cx.notify();
        }
        if self.asks_whom() != Some(talk.agent) {
            self.pick(talk.agent, cx);
        }
        if self.is_the_circle() {
            self.turns_back_from(talk.id, cx);
        } else if self.opened == Some(talk.id) {
            match self.visits.pops(1) {
                true => self.leave(cx),
                false => self.step_under(cx),
            }
        }
    }
}
