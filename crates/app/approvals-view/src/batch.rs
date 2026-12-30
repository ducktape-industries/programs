//! What one press of Approve or Decline over many requests sends: each chosen request on its own,
//! oldest first, and how each stood. One refused leaves the others standing.
use view::accounts::Names;
use view::prelude::*;

use crate::alike::{self, Group};
use crate::read::Asked;
use crate::send::{Over, Stands, Stop, Verb};
use crate::words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stood {
    Next,
    Sending,
    Landed,
    Over(Over),
    Stopped,
}

pub(crate) struct Each {
    pub(crate) asked: Asked,
    pub(crate) verb: Verb,
    pub(crate) stood: Stood,
    pub(crate) stop: Option<Stop>,
    pub(crate) passed_to: Vec<u64>,
}

impl Each {
    pub(crate) fn names(&self) -> impl Iterator<Item = u64> {
        let over = match &self.stood {
            Stood::Over(Over::Answered { by, .. } | Over::TakenBack { by }) => Some(*by),
            _ => None,
        };
        let asked = self.asked.asks.accounts().into_iter();
        asked.chain(self.passed_to.iter().copied()).chain(over)
    }

    pub(crate) fn waits_for(&self, names: &Names) -> Option<String> {
        let is_passed_on = self.stood == Stood::Landed && !self.passed_to.is_empty();
        is_passed_on.then(|| {
            let whom = self.passed_to.iter();
            let whom: Vec<String> = whom.map(|by| crate::ui::called(names, *by)).collect();
            words::waits_for(&whom)
        })
    }

    pub(crate) fn stands(&self) -> Option<Stands> {
        let last = self.stop.as_ref().map(|stop| stop.stands);
        match self.stood {
            Stood::Landed | Stood::Over(_) => None,
            Stood::Next | Stood::Sending | Stood::Stopped => Some(last.unwrap_or(Stands::Refused)),
        }
    }
}

pub(crate) struct Batch {
    pub(crate) each: Vec<Each>,
    pub(crate) groups: Vec<Group>,
    pub(crate) turns: Vec<usize>,
    pub(crate) steps: design::Moves<u64, Option<design::Step>>,
}

impl Batch {
    pub(crate) fn of(names: &Names, chosen: Vec<Asked>, verb: Verb) -> Batch {
        let mut groups = alike::requests(names, &chosen);
        groups.sort_by_key(|group| !group.is_alone());
        let each = chosen.into_iter().map(|asked| Each {
            asked,
            verb,
            stood: Stood::Next,
            stop: None,
            passed_to: Vec::new(),
        });
        Batch {
            each: each.collect(),
            groups,
            turns: Vec::new(),
            steps: design::Moves::default(),
        }
    }

    pub(crate) fn is_out(&self) -> bool {
        !self.turns.is_empty()
    }

    pub(crate) fn has_yet_to_send(&self, n: u64) -> bool {
        let unsent = |each: &Each| matches!(each.stood, Stood::Next | Stood::Sending);
        let mut each = self.each.iter();
        self.is_first_pass() && each.any(|each| each.asked.n == n && unsent(each))
    }

    pub(crate) fn is_first_pass(&self) -> bool {
        self.is_out() && self.turns.len() == self.each.len()
    }

    pub(crate) fn all_landed(&self) -> bool {
        self.each.iter().all(|each| each.stood == Stood::Landed)
    }

    pub(crate) fn stopped_short(&self) -> bool {
        !self.is_out() && !self.all_landed()
    }

    pub(crate) fn landed(&self, verb: Verb) -> usize {
        let landed = |each: &&Each| each.verb == verb && each.stood == Stood::Landed;
        self.each.iter().filter(landed).count()
    }

    fn over(&self) -> usize {
        let over = |each: &&Each| matches!(each.stood, Stood::Over(_));
        self.each.iter().filter(over).count()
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
                (self.landed(Verb::Approve), say!(approved_in_text)),
                (self.landed(Verb::Decline), say!(declined_in_text)),
                (self.landed(Verb::PassOn), say!(passed_on)),
                (self.over(), say!(over_already)),
                (self.stopped(Stands::NeedsAnother), say!(needs_someone_else)),
                (self.stopped(Stands::Refused), say!(refused_in_text)),
                (
                    self.stopped(Stands::NeedsPress),
                    say!(waiting_for_your_press),
                ),
                (self.stopped(Stands::Unrecorded), say!(ran_not_recorded)),
                (self.stopped(Stands::Unknown), say!(not_known_yet)),
            ]),
        }
    }
}
