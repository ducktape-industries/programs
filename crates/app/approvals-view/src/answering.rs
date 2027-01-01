//! What one reader chose to answer and sent, one send at a time, and why what stopped did. It goes
//! once somebody else is here, and a send still out with it, so nobody signs what another began.
use std::collections::{BTreeMap, BTreeSet};

use view::prelude::*;

use crate::batch::{Batch, Stood};
use crate::guarded::Approves;
use crate::lists::Waited;
use crate::read::Asked;
use crate::send::{self, Came, Sent, Signing, Stands, Stop, Verb};
use crate::{Lists, Requests, Screen, words};

pub(crate) enum Gathered {
    Ticked(BTreeSet<u64>),
    Sent(Batch),
}

impl Default for Gathered {
    fn default() -> Self {
        Gathered::Ticked(BTreeSet::new())
    }
}

/// A button of the open card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// What the request offers its reader, by its place.
    Offered(usize),
    Decision,
    PassOn,
}

struct Out {
    press: Option<(u64, Press)>,
    _sent: Task<()>,
}

#[derive(Default)]
pub(crate) struct Answering {
    gathered: Gathered,
    stopped: BTreeMap<u64, Stop>,
    out: Option<Out>,
    landed_unread: Option<(u64, Press)>,
}

impl Answering {
    pub(crate) fn is_sending(&self) -> bool {
        self.out.is_some()
    }

    pub(crate) fn acting_on(&self, n: u64) -> Option<Press> {
        let sent = self.out.as_ref().and_then(|out| out.press);
        let (acted, press) = sent.or(self.landed_unread)?;
        (acted == n).then_some(press)
    }

    pub(crate) fn card_tells_of(&mut self, n: u64) {
        let landed = self.landed_unread.take_if(|(acted, _)| *acted == n);
        if landed.is_some() {
            self.stopped.remove(&n);
        }
    }

    /// Whoever needed another's signature may have been let in since, so the card opened anew offers
    /// its Approve again.
    pub(crate) fn leaves(&mut self, n: u64) {
        self.card_tells_of(n);
        let needs_another = |stop: &Stop| stop.stands == Stands::NeedsAnother;
        if self.stop_of(n).is_some_and(needs_another) {
            self.stopped.remove(&n);
        }
    }

    pub(crate) fn stop_of(&self, n: u64) -> Option<&Stop> {
        self.stopped.get(&n)
    }

    pub(crate) fn batch(&self) -> Option<&Batch> {
        match &self.gathered {
            Gathered::Ticked(_) => None,
            Gathered::Sent(batch) => Some(batch),
        }
    }

    pub(crate) fn gathers(&self) -> bool {
        self.batch().is_some() || self.ticked() > 0
    }

    pub(crate) fn ticked(&self) -> usize {
        match &self.gathered {
            Gathered::Ticked(ticked) => ticked.len(),
            Gathered::Sent(_) => 0,
        }
    }

    pub(crate) fn tells(&self) -> Option<design::Said> {
        let ticked = self.ticked();
        match self.batch() {
            Some(batch) if batch.stopped_short() => Some(design::Said::alert(batch.title())),
            Some(batch) => Some(design::Said::polite(batch.title())),
            None if ticked > 0 => Some(design::Said::polite(words::selected(ticked))),
            None => None,
        }
    }

    pub(crate) fn is_ticked(&self, n: u64) -> bool {
        match &self.gathered {
            Gathered::Ticked(ticked) => ticked.contains(&n),
            Gathered::Sent(batch) => batch.has_yet_to_send(n),
        }
    }

    fn batch_mut(&mut self) -> Option<&mut Batch> {
        match &mut self.gathered {
            Gathered::Ticked(_) => None,
            Gathered::Sent(batch) => Some(batch),
        }
    }

    fn put_away(&mut self) {
        let is_over = self.batch().is_some_and(|batch| !batch.is_out());
        if is_over {
            self.gathered = Gathered::default();
        }
    }

    fn ticks(&mut self) -> Option<&mut BTreeSet<u64>> {
        self.put_away();
        match &mut self.gathered {
            Gathered::Ticked(ticked) => Some(ticked),
            Gathered::Sent(_) => None,
        }
    }

    fn keep(&mut self, waiting: &BTreeSet<u64>) {
        if let Gathered::Ticked(ticked) = &mut self.gathered {
            ticked.retain(|n| waiting.contains(n));
        }
        let landed = self.landed_unread.map(|(n, _)| n);
        self.stopped.retain(|n, stop| {
            let ran = stop.stands == Stands::Unrecorded;
            ran || landed == Some(*n) || waiting.contains(n)
        });
    }
}

impl Requests {
    pub(crate) fn tick(&mut self, every: &[u64], cx: &mut Context<Self>) {
        if self.answering.is_sending() {
            return;
        }
        let Some(ticked) = self.answering.ticks() else {
            return;
        };
        let all = every.iter().all(|n| ticked.contains(n));
        for n in every {
            match all {
                true => ticked.remove(n),
                false => ticked.insert(*n),
            };
        }
        match self.screen {
            Screen::Lists => cx.notify(),
            _ => self.go(Screen::Gathered, cx),
        }
    }

    pub(crate) fn gather(&mut self, every: &[u64], cx: &mut Context<Self>) {
        if let Some(ticked) = self.answering.ticks() {
            ticked.extend(every);
        }
        self.go(Screen::Gathered, cx);
    }

    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ticked) = self.answering.ticks() {
            ticked.clear();
        }
        self.leave_gathered(window, cx);
    }

    pub(crate) fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.answering.put_away();
        self.leave_gathered(window, cx);
    }

    fn leave_gathered(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Gathered => self.step_back(window, cx),
            _ => {
                self.gives_the_list_the_keys(window);
                cx.notify()
            }
        }
    }

    pub(crate) fn waited(&mut self, lists: Entity<Lists>, _: &Waited, cx: &mut Context<Self>) {
        self.name_origins(cx);
        let waiting = lists.get().numbers();
        self.answering.keep(&waiting);
        let nothing_gathered = self.screen == Screen::Gathered && !self.answering.gathers();
        if nothing_gathered {
            self.back(cx);
        }
        cx.notify();
    }

    pub(crate) fn act(&mut self, press: Press, cx: &mut Context<Self>) {
        if self.answering.is_sending() {
            return;
        }
        let card = self.card.as_ref().map(Entity::get);
        let shown = card.as_ref().and_then(|card| card.drawn());
        let (Some(reader), Some(shown)) = (self.reader, shown) else {
            return;
        };
        if shown.asked.asks.decision().is_some() {
            return;
        }
        let action = match press {
            Press::Decision => return,
            Press::Offered(at) => match shown.actions.get(at) {
                Some(action) => Some(action.clone()),
                None => return,
            },
            Press::PassOn => None,
        };
        let n = shown.asked.n;
        if self.answering.acting_on(n).is_some() {
            return;
        }
        let signing = Signing {
            reader,
            n,
            called: shown.asked.asks.things(self.names()),
            held: self.answering.stop_of(n).cloned(),
        };
        let approves = action.as_ref().is_some_and(send::is_a_yes);
        let agrees_to = action.as_ref().and_then(send::agrees_to);
        let host = cx.host();
        let sent = async move {
            Ok::<_, Error>(match &action {
                Some(action) => send::act(&host, &signing, action).await,
                None => send::answer(&host, &signing, Verb::PassOn).await,
            })
        };
        let sent = cx.land(sent, move |view, sent, cx| {
            view.acted((n, press), approves, sent, cx);
            if let (Some(by), Some(card)) = (agrees_to, &view.card) {
                card.update(cx, |card, cx| card.agreed(n, by, cx));
            }
        });
        self.answering.out = Some(Out {
            press: Some((n, press)),
            _sent: sent,
        });
        cx.notify();
    }

    pub(crate) fn decide(
        &mut self,
        n: u64,
        answer: Option<approvals_contract::DecisionAnswer>,
        cx: &mut Context<Self>,
    ) {
        let pending = self.answering.is_sending() || self.answering.acting_on(n).is_some();
        if pending {
            return;
        }
        let card = self.card.as_ref().map(Entity::get);
        let Some(shown) = card.as_deref().and_then(crate::Card::shown) else {
            return;
        };
        let stale = shown.asked.n != n
            || shown.asked.asks.decision().is_none()
            || shown.edition.next.is_some();
        if stale {
            return;
        }
        let op = match answer {
            Some(answer) if shown.waits => approvals_contract::Op::AnswerDecision { n, answer },
            None if shown.may_withdraw(self.reader) => approvals_contract::Op::Withdraw { n },
            _ => return,
        };
        let host = cx.host();
        let sent = cx.land(
            async move { Ok::<_, Error>(send::decision(&host, op).await) },
            move |view, sent, cx| {
                view.acted((n, Press::Decision), false, sent, cx);
            },
        );
        self.answering.out = Some(Out {
            press: Some((n, Press::Decision)),
            _sent: sent,
        });
        cx.notify();
    }

    fn acted(
        &mut self,
        (n, press): (u64, Press),
        approves: bool,
        sent: Result<Sent, Error>,
        cx: &mut Context<Self>,
    ) {
        self.answering.out = None;
        let sent = sent.unwrap_or_else(|refused| Err(Stop::refused(&refused)));
        match &sent {
            Ok(Came::InTime) if approves => cx.haptic(Haptic::Done),
            Err(stop) if stop.did_not_go => cx.haptic(Haptic::Failed),
            _ => {}
        }
        match sent {
            Err(stop) if stop.is_declined => {}
            Err(stop) => {
                self.answering.stopped.insert(n, stop);
            }
            Ok(_) => {
                self.answering.landed_unread = Some((n, press));
                if !self.card_offers(n) {
                    self.answering.card_tells_of(n);
                }
            }
        }
        cx.notify();
    }

    fn card_offers(&self, n: u64) -> bool {
        let card = self.card.as_ref().map(Entity::get);
        let shown = card.as_ref().and_then(|card| card.drawn());
        shown.is_some_and(|shown| shown.asked.n == n && (shown.waits || !shown.actions.is_empty()))
    }

    fn ticked(&self) -> Vec<Asked> {
        let Some(lists) = self.lists.as_ref().map(Entity::get) else {
            return Vec::new();
        };
        let waiting = lists.waits().into_iter().flat_map(|waiting| &waiting.asked);
        let ticked = waiting
            .filter(|asked| asked.asks.decision().is_none() && self.answering.is_ticked(asked.n));
        ticked.cloned().collect()
    }

    pub(crate) fn answer_ticked(&mut self, verb: Verb, cx: &mut Context<Self>) {
        if self.answering.is_sending() {
            return;
        }
        let chosen = self.ticked();
        let turns = (0..chosen.len()).collect();
        let batch = Batch::of(self.accounts.names(), chosen, verb);
        self.answering.gathered = Gathered::Sent(batch);
        self.send_each(turns, cx);
    }

    pub(crate) fn answer_again(&mut self, at: usize, verb: Verb, cx: &mut Context<Self>) {
        if self.answering.is_sending() {
            return;
        }
        let batch = self.answering.batch_mut();
        if let Some(each) = batch.and_then(|batch| batch.each.get_mut(at)) {
            each.verb = verb;
            self.send_each(vec![at], cx);
        }
    }

    fn send_each(&mut self, turns: Vec<usize>, cx: &mut Context<Self>) {
        let (Some(reader), Some(batch)) = (self.reader, self.answering.batch_mut()) else {
            return;
        };
        batch.turns = turns.clone();
        let mut verbs = turns.iter().filter_map(|at| batch.each.get(*at));
        let approves = verbs.all(|each| each.verb == Verb::Approve);
        let asks_once =
            approves && turns.len() > 1 && self.guarded.approves() == Approves::OnceChecked;
        let host = cx.host();
        let sent = cx.spawn(async move |this, cx| {
            if asks_once {
                let signing = this.update(cx, |view, cx| {
                    let signing = turns.iter().map(|at| view.turn(*at, reader, cx));
                    signing.map(|turn| Some(turn?.0)).collect()
                });
                let Ok(Some(signing)): Result<Option<Vec<Signing>>, _> = signing else {
                    return;
                };
                let sent = send::approve_together(&host, &signing).await;
                let _ = this.update(cx, |view, cx| {
                    for (at, sent) in turns.into_iter().zip(sent) {
                        view.stood(at, sent, cx);
                    }
                    view.all_sent(cx);
                });
                return;
            }
            for at in turns {
                let turn = this.update(cx, |view, cx| view.turn(at, reader, cx));
                let Ok(Some((signing, verb))) = turn else {
                    return;
                };
                let sent = send::answer(&host, &signing, verb).await;
                if this
                    .update(cx, |view, cx| view.stood(at, sent, cx))
                    .is_err()
                {
                    return;
                }
            }
            let _ = this.update(cx, |view, cx| view.all_sent(cx));
        });
        self.answering.out = Some(Out {
            press: None,
            _sent: sent,
        });
        cx.notify();
    }

    fn turn(&mut self, at: usize, reader: u64, cx: &mut Context<Self>) -> Option<(Signing, Verb)> {
        let names = self.accounts.names();
        let each = self.answering.batch_mut()?.each.get_mut(at)?;
        each.stood = Stood::Sending;
        let (n, verb, last) = (each.asked.n, each.verb, each.stop.clone());
        let called = each.asked.asks.things(names);
        let held = self.answering.stopped.remove(&n);
        cx.notify();
        let signing = Signing {
            reader,
            n,
            called,
            held: last.or(held),
        };
        Some((signing, verb))
    }

    fn stood(&mut self, at: usize, sent: Sent, cx: &mut Context<Self>) {
        let batch = self.answering.batch_mut();
        let Some(each) = batch.and_then(|batch| batch.each.get_mut(at)) else {
            return;
        };
        let n = each.asked.n;
        let passed_to = each.stop.take().filter(|_| each.verb == Verb::PassOn);
        each.passed_to = passed_to.map(|stop| stop.needs).unwrap_or_default();
        (each.stood, each.stop) = match sent {
            Ok(Came::InTime) => (Stood::Landed, None),
            Ok(Came::TooLate(over)) => (Stood::Over(over), None),
            Err(stop) => (Stood::Stopped, Some(stop)),
        };
        let stop = each.stop.clone().filter(|stop| !stop.is_declined);
        self.answering.stopped.extend(stop.map(|stop| (n, stop)));
        cx.notify();
    }

    fn all_sent(&mut self, cx: &mut Context<Self>) {
        self.answering.out = None;
        if let Some(batch) = self.answering.batch_mut() {
            batch.turns.clear();
            let mut stops = batch.each.iter().filter_map(|each| each.stop.as_ref());
            if stops.any(|stop| stop.did_not_go) {
                cx.haptic(Haptic::Failed);
            } else if batch.landed(Verb::Approve) > 0 {
                cx.haptic(Haptic::Done);
            }
        }
        cx.notify();
    }
}
