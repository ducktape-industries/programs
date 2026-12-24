//! What one press of Approve or Decline over many requests sends: each chosen request on its own,
//! oldest first, and how each stood. One refused leaves the others standing.
use view::accounts::Names;
use view::prelude::*;

use crate::alike::{self, Group};
use crate::read::Asked;
use crate::send::{self, Sent, Stands, Stop, Verb};
use crate::{Requests, Screen, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stood {
    Next,
    Sending,
    Landed,
    Stopped,
}

pub(crate) struct Each {
    pub(crate) asked: Asked,
    pub(crate) verb: Verb,
    pub(crate) stood: Stood,
    pub(crate) stop: Option<Stop>,
}

impl Each {
    pub(crate) fn stands(&self) -> Option<Stands> {
        let last = self.stop.as_ref().map(|stop| stop.stands);
        match self.stood {
            Stood::Landed => None,
            Stood::Next | Stood::Sending | Stood::Stopped => Some(last.unwrap_or(Stands::Refused)),
        }
    }
}

pub(crate) struct Batch {
    pub(crate) each: Vec<Each>,
    pub(crate) groups: Vec<Group>,
    turns: Vec<usize>,
    out: Option<Task<()>>,
}

impl Batch {
    fn of(names: &Names, chosen: Vec<Asked>, verb: Verb) -> Batch {
        let mut groups = alike::requests(names, &chosen);
        groups.sort_by_key(|group| !group.is_alone());
        let each = chosen.into_iter().map(|asked| Each {
            asked,
            verb,
            stood: Stood::Next,
            stop: None,
        });
        Batch {
            each: each.collect(),
            groups,
            turns: Vec::new(),
            out: None,
        }
    }

    pub(crate) fn is_out(&self) -> bool {
        self.out.is_some()
    }

    pub(crate) fn is_first_pass(&self) -> bool {
        self.is_out() && self.turns.len() == self.each.len()
    }

    pub(crate) fn all_landed(&self) -> bool {
        self.each.iter().all(|each| each.stood == Stood::Landed)
    }

    fn landed(&self, verb: Verb) -> usize {
        let landed = |each: &&Each| each.verb == verb && each.stood == Stood::Landed;
        self.each.iter().filter(landed).count()
    }

    fn stopped(&self, stands: Stands) -> usize {
        let ours = |each: &&Each| each.stands() == Some(stands);
        self.each.iter().filter(ours).count()
    }

    pub(crate) fn progress(&self) -> (usize, usize, Verb) {
        let landed = |at: &&usize| self.each[**at].stood == Stood::Landed;
        let verb = self.turns.first().map(|at| self.each[*at].verb);
        (
            self.turns.iter().filter(landed).count(),
            self.turns.len(),
            verb.unwrap_or(Verb::Approve),
        )
    }

    pub(crate) fn title(&self) -> String {
        let (_, turns, verb) = self.progress();
        match self.is_out() {
            true => words::sending(verb, turns),
            false => words::tally(&[
                (self.landed(Verb::Approve), words::APPROVED),
                (self.landed(Verb::Decline), words::DECLINED),
                (self.stopped(Stands::Refused), words::REFUSED),
                (self.stopped(Stands::NeedsPress), words::NEED_PRESS),
                (self.stopped(Stands::Unrecorded), words::UNRECORDED),
                (self.stopped(Stands::Unknown), words::NOT_KNOWN),
            ]),
        }
    }
}

impl Requests {
    pub(crate) fn is_sending(&self) -> bool {
        let batch_out = self.batch.as_ref().is_some_and(Batch::is_out);
        batch_out || self.acting.is_some()
    }

    pub(crate) fn answer_ticked(&mut self, verb: Verb, cx: &mut Context<Self>) {
        if self.is_sending() {
            return;
        }
        let Some(waiting) = self.waits() else {
            return;
        };
        let ticked = |asked: &&Asked| self.ticked.contains(&asked.n);
        let chosen: Vec<Asked> = waiting.asked.iter().filter(ticked).cloned().collect();
        let turns = (0..chosen.len()).collect();
        self.batch = Some(Batch::of(self.names(), chosen, verb));
        self.send_each(turns, cx);
    }

    pub(crate) fn answer_again(&mut self, at: usize, verb: Verb, cx: &mut Context<Self>) {
        if self.is_sending() {
            return;
        }
        if let Some(each) = self.each_of_batch(at) {
            each.verb = verb;
            self.send_each(vec![at], cx);
        }
    }

    fn each_of_batch(&mut self, at: usize) -> Option<&mut Each> {
        self.batch.as_mut()?.each.get_mut(at)
    }

    fn send_each(&mut self, turns: Vec<usize>, cx: &mut Context<Self>) {
        let (Some(reader), Some(batch)) = (self.reader, self.batch.as_mut()) else {
            return;
        };
        batch.turns = turns.clone();
        let host = cx.host();
        batch.out = Some(cx.spawn(async move |this, cx| {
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
        }));
        cx.notify();
    }

    fn turn(&mut self, at: usize, cx: &mut Context<Self>) -> Option<(u64, Verb, Option<Stop>)> {
        let each = self.each_of_batch(at)?;
        each.stood = Stood::Sending;
        let (n, verb) = (each.asked.n, each.verb);
        let last = each.stop.clone();
        let held = self.stopped.remove(&n);
        cx.notify();
        Some((n, verb, last.or(held)))
    }

    fn stood(&mut self, at: usize, sent: Sent, cx: &mut Context<Self>) {
        let Some(each) = self.each_of_batch(at) else {
            return;
        };
        let n = each.asked.n;
        each.stop = sent.err();
        each.stood = match each.stop {
            None => Stood::Landed,
            Some(_) => Stood::Stopped,
        };
        let stop = each.stop.clone();
        self.ticked.remove(&n);
        self.stopped.extend(stop.map(|stop| (n, stop)));
        cx.notify();
    }

    fn all_sent(&mut self, cx: &mut Context<Self>) {
        if let Some(batch) = self.batch.as_mut() {
            batch.out = None;
            if batch.landed(Verb::Approve) > 0 {
                cx.haptic(Haptic::Done);
            }
        }
        cx.notify();
    }

    pub(crate) fn put_away(&mut self) {
        let over = self.batch.as_ref().is_some_and(|batch| !batch.is_out());
        if over {
            self.batch = None;
        }
    }

    pub(crate) fn done(&mut self, cx: &mut Context<Self>) {
        self.put_away();
        match self.screen {
            Screen::Gathered => self.step_back(cx),
            _ => cx.notify(),
        }
    }
}
