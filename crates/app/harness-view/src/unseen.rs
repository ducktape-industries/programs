//! What is told of the Agents view as it happens, to one who does not see it: how a write goes and what
//! the press that confirms one does, and what is said for a person on the conversation's page that is
//! open. Every step an agent takes is on the page to be read, and is never told.
use view::design::{self, Said};
use working_view::Hold;

use crate::record::{How, Says};
use crate::sends::Sent;
use crate::ui::said::Text;
use crate::words::{closes, removes, revokes};
use crate::{Agents, Arm};

/// The last write that was done here, numbered so that the same words are told again of the next.
#[derive(Clone, Debug, Default)]
pub(crate) struct Done {
    number: u64,
    words: Option<String>,
}

impl Agents {
    pub(crate) fn is_done(&mut self, sent: &Sent) {
        self.done = Done {
            number: self.done.number + 1,
            words: Some(format!("{}: done", sent.doing)),
        };
    }

    pub(crate) fn tells(&self) -> Option<Said> {
        if let Some(notice) = &self.notice {
            return Some(Said::alert(notice.clone()));
        }
        if let Some(sent) = &self.acting {
            return Some(Said::polite(sent.doing.clone()));
        }
        if let Some(asked) = self.arming.and_then(|arm| self.asks(arm)) {
            return Some(Said::polite(asked));
        }
        let done = self.done.words.clone()?;
        Some(Said::polite(done).numbered(self.done.number))
    }

    pub(crate) fn tells_of_the_page(&self) -> Option<Said> {
        let record = self.record();
        let (lead, bearing) = record.lead()?;
        let called = self.called();
        let name = called.name(bearing.row.agent);
        let is_on_the_reader = |hold: &Hold| self.me.is_some_and(|me| hold.is_on(me));
        let came = match record.how(lead) {
            How::Answered(answered) => Some((answered.at, format!("{name} answered"))),
            How::Stopped => {
                let failed = bearing.failed.as_ref();
                failed.map(|failed| (failed.time, format!("{name} stopped on an error")))
            }
            How::Waits(hold, since) if is_on_the_reader(&hold) => {
                Some((since, format!("{name} waits for your answer")))
            }
            How::Works | How::AsksAgain | How::Waits(..) | How::Rests => None,
        };
        let says = record.said_by(None).map(|(says, moment)| {
            let (Says::Line(words) | Says::Answer(words)) = says;
            let line = Text::of(&words, &record.labels, called.names).line(called.names);
            (moment.map_or(0, |moment| moment.time), line)
        });
        let told = [came, says].into_iter().flatten();
        let (times, words): (Vec<u64>, Vec<String>) = told.unzip();
        let newest = times.into_iter().max()?;
        Some(Said::polite(design::heard(words)).numbered(newest))
    }

    fn asks(&self, arm: Arm) -> Option<String> {
        match arm {
            Arm::Remove(agent) => Some(removes(&self.agent_name(agent))),
            Arm::Revoke(agent) => Some(revokes(&self.agent_name(agent))),
            Arm::Close(_) => self.transcript().map(|shown| closes(&shown)),
            Arm::Rename(_) | Arm::Suspend(_) | Arm::Resume(_) => None,
        }
    }
}
