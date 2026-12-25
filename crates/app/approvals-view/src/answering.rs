//! What one reader chose to answer and sent, one send at a time, and why what stopped did. It goes
//! once somebody else is here, and a send still out with it, so nobody signs what another began.
use std::collections::{BTreeMap, BTreeSet};

use view::prelude::*;

use crate::batch::{Batch, Stood};
use crate::lists::Waited;
use crate::read::Asked;
use crate::send::{self, Came, Sent, Stands, Stop, Verb};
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

struct Out {
    verb: Option<(u64, usize)>,
    _sent: Task<()>,
}

#[derive(Default)]
pub(crate) struct Answering {
    gathered: Gathered,
    stopped: BTreeMap<u64, Stop>,
    out: Option<Out>,
}

impl Answering {
    pub(crate) fn is_sending(&self) -> bool {
        self.out.is_some()
    }

    pub(crate) fn acting_on(&self, n: u64) -> Option<usize> {
        let (acted, at) = self.out.as_ref()?.verb?;
        (acted == n).then_some(at)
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
        self.stopped.retain(|n, stop| {
            let ran = stop.stands == Stands::Unrecorded;
            ran || waiting.contains(n)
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
        if !self.answering.is_sending()
            && let Some(ticked) = self.answering.ticks()
        {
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

    pub(crate) fn act(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.answering.is_sending() {
            return;
        }
        let Some(card) = self.card.as_ref().map(Entity::get) else {
            return;
        };
        let action = card.shown().and_then(|shown| shown.actions.get(at));
        let Some(action) = action.cloned() else {
            return;
        };
        let n = card.n;
        let held = self.answering.stopped.remove(&n);
        let approves = action.label == approvals_contract::APPROVE;
        let (host, reader) = (cx.host(), self.reader);
        let sent = async move {
            Ok::<_, Error>(send::act(&host, reader, n, &action, held.as_ref()).await)
        };
        let sent = cx.land(sent, move |view, sent, cx| {
            view.acted(n, approves, sent, cx)
        });
        self.answering.out = Some(Out {
            verb: Some((n, at)),
            _sent: sent,
        });
        cx.notify();
    }

    fn acted(&mut self, n: u64, approves: bool, sent: Result<Sent, Error>, cx: &mut Context<Self>) {
        self.answering.out = None;
        let sent = sent.unwrap_or_else(|refused| Err(Stop::refused(&refused)));
        match &sent {
            Ok(Came::InTime) if approves => cx.haptic(Haptic::Done),
            Err(stop) if stop.did_not_go => cx.haptic(Haptic::Failed),
            _ => {}
        }
        let stop = sent.err();
        self.answering.stopped.extend(stop.map(|stop| (n, stop)));
        cx.notify();
    }

    fn ticked(&self) -> Vec<Asked> {
        let Some(lists) = self.lists.as_ref().map(Entity::get) else {
            return Vec::new();
        };
        let waiting = lists.waits().into_iter().flat_map(|waiting| &waiting.asked);
        let ticked = waiting.filter(|asked| self.answering.is_ticked(asked.n));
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
        let host = cx.host();
        let sent = cx.spawn(async move |this, cx| {
            for at in turns {
                let turn = this.update(cx, |view, cx| view.turn(at, cx));
                let Ok(Some((n, verb, held))) = turn else {
                    return;
                };
                let sent = send::answer(&host, reader, n, verb, held.as_ref()).await;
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
            verb: None,
            _sent: sent,
        });
        cx.notify();
    }

    fn turn(&mut self, at: usize, cx: &mut Context<Self>) -> Option<(u64, Verb, Option<Stop>)> {
        let each = self.answering.batch_mut()?.each.get_mut(at)?;
        each.stood = Stood::Sending;
        let (n, verb, last) = (each.asked.n, each.verb, each.stop.clone());
        let held = self.answering.stopped.remove(&n);
        cx.notify();
        Some((n, verb, last.or(held)))
    }

    fn stood(&mut self, at: usize, sent: Sent, cx: &mut Context<Self>) {
        let batch = self.answering.batch_mut();
        let Some(each) = batch.and_then(|batch| batch.each.get_mut(at)) else {
            return;
        };
        let n = each.asked.n;
        (each.stood, each.stop) = match sent {
            Ok(Came::InTime) => (Stood::Landed, None),
            Ok(Came::TooLate(over)) => (Stood::Over(over), None),
            Err(stop) => (Stood::Stopped, Some(stop)),
        };
        let stop = each.stop.clone();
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
