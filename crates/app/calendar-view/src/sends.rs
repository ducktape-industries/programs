//! What a person did, sent as ops in the order it was done. What belongs to one press goes as one
//! write, all of it or nothing, so that a form with several changed parts never lands in half.
use std::collections::VecDeque;

use borsh::BorshDeserialize;
use calendar_contract::{EventId, Op, Time, When, Words};
use view::bulk;
use view::host::Ended;
use view::methods::{BulkStep, Bulked};
use view::prelude::*;

use crate::pasting::Began;
use crate::{Calendar, Route};

/// The number of one press among those that sent something: what waits for it, a form or a sheet, goes by
/// how that very one ended.
pub(crate) type ActId = u64;

/// What came of something a person did, said at the foot of the page until the next thing they do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    pub(crate) words: String,
    pub(crate) is_refusal: bool,
    /// What undoes it, where one press can.
    pub(crate) back: Vec<BulkStep>,
}

/// What follows once it went through.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Then {
    Nothing,
    Says {
        words: String,
        back: Vec<BulkStep>,
    },
    /// What an event goes by from one of its times on is another rule now. The time from which it is put
    /// back is called as the program answers.
    SaysOfTheRule {
        words: String,
        event: EventId,
        was: When,
    },
    /// The event it made, with what only its people read of it.
    Opens(Option<Words>),
    /// What only its people read, over the words that stood when the form was opened.
    Writes {
        event: EventId,
        over: u32,
        words: Words,
    },
    /// What it had an app bring is let go of again, since whoever asked for that turned back.
    LetsGo(Began),
}

struct Act {
    id: ActId,
    steps: Vec<BulkStep>,
    then: Then,
}

struct Out {
    id: ActId,
    then: Then,
    _answer: Task<()>,
}

#[derive(Default)]
pub(crate) struct Sends {
    last: ActId,
    waiting: VecDeque<Act>,
    out: Option<Out>,
}

impl Sends {
    pub(crate) fn is_out(&self) -> bool {
        self.out.is_some()
    }

    /// The number of what is sent next.
    pub(crate) fn begins(&mut self) -> ActId {
        self.last += 1;
        self.last
    }

    /// Takes an act back that still waits, and has something else follow one that is out. Whether it had
    /// ended before, so that nothing follows it by itself.
    pub(crate) fn turns_back(&mut self, act: ActId, then: Then) -> bool {
        let waited = self.waiting.len();
        self.waiting.retain(|one| one.id != act);
        if self.waiting.len() < waited {
            return false;
        }
        let out = self.out.as_mut().filter(|out| out.id == act);
        match out {
            Some(out) => {
                out.then = then;
                false
            }
            None => true,
        }
    }
}

/// What the first step of a write answered: the number of the event it made, or the time it named.
fn answer<T: BorshDeserialize>(output: &[u8]) -> Option<T> {
    let outputs: Vec<Vec<u8>> = view::methods::decode(output).ok()?;
    borsh::from_slice(outputs.first()?).ok()
}

impl Calendar {
    pub(crate) fn step(&self, op: &Op) -> BulkStep {
        BulkStep {
            target: self.runs_as.clone(),
            body: view::methods::encode(op),
            fills: Vec::new(),
        }
    }

    pub(crate) fn act(&mut self, ops: &[Op], then: Then, cx: &mut Context<Self>) -> ActId {
        let steps = ops.iter().map(|op| self.step(op)).collect();
        self.sends(steps, then, cx)
    }

    pub(crate) fn sends(
        &mut self,
        steps: Vec<BulkStep>,
        then: Then,
        cx: &mut Context<Self>,
    ) -> ActId {
        let id = self.sends.begins();
        self.sends_as(id, steps, then, cx);
        id
    }

    pub(crate) fn sends_as(
        &mut self,
        id: ActId,
        steps: Vec<BulkStep>,
        then: Then,
        cx: &mut Context<Self>,
    ) {
        self.said = None;
        self.sends.waiting.push_back(Act { id, steps, then });
        self.send_next(cx);
        cx.notify();
    }

    fn send_next(&mut self, cx: &mut Context<Self>) {
        if self.sends.is_out() {
            return;
        }
        let Some(act) = self.sends.waiting.pop_front() else {
            return;
        };
        let program = act.steps.first().map(|step| step.target.clone());
        let (host, steps) = (cx.host(), act.steps);
        let sent = async move {
            let answer = bulk::send(&host, steps).await.map(Bulked::submitted);
            host.ended(&program.unwrap_or_default(), answer).await
        };
        let answer = cx.hear(sent, |view, ended, cx| {
            let Some(out) = view.sends.out.take() else {
                return;
            };
            view.answered(out, &ended, cx);
            view.send_next(cx);
            cx.notify();
        });
        self.sends.out = Some(Out {
            id: act.id,
            then: act.then,
            _answer: answer,
        });
    }

    fn answered(&mut self, act: Out, ended: &Ended, cx: &mut Context<Self>) {
        let Ended::Applied(output) = ended else {
            self.held.comes_back(Some(act.id));
            return self.did_not_go_through(&act, ended);
        };
        let form = self.form.take_if(|form| form.out == Some(act.id));
        self.over.take_if(|over| over.waits_for(act.id));
        match act.then {
            Then::Nothing => {}
            Then::Says { words, back } => self.says(words, back),
            Then::SaysOfTheRule { words, event, was } => {
                let back = answer(output).map(|from: Time| Op::SetWhen {
                    event,
                    from,
                    when: was,
                });
                let back = back.iter().map(|op| self.step(op)).collect();
                self.says(words, back);
            }
            Then::Writes { event, over, words } => self.writes(event, over, words, cx),
            Then::Opens(words) => {
                if let Some(event) = answer(output) {
                    if let Some(words) = words {
                        self.writes(event, 0, words, cx);
                    }
                    // whoever closed the form meanwhile is at something else by now
                    if let Some(form) = form {
                        let stands = form.stands_where_it_was_pressed();
                        let pressed = stands.map(|day| (day, None));
                        self.go_from(Route::Event(event, None), pressed, cx);
                    }
                }
            }
            Then::LetsGo(began) => self.lets_go_of_what_came(began, cx),
        }
    }

    /// What was refused is said where it was asked for: in the form or the sheet that waits for it, else
    /// at the foot of the page.
    fn did_not_go_through(&mut self, act: &Out, ended: &Ended) {
        if matches!(act.then, Then::LetsGo(_)) {
            // nothing came, and nobody waits for it any more
            return;
        }
        let why = design::ended(ended).filter(|_| !ended.is_declined());
        let form = self.form.as_mut();
        if let Some(form) = form.filter(|form| form.out == Some(act.id)) {
            form.out = None;
            form.refused = why;
            return;
        }
        let moving = self.moving_mut();
        if let Some(moving) = moving.filter(|moving| moving.out == Some(act.id)) {
            if !moving.is_dropped {
                moving.out = None;
                moving.refused = why;
                return;
            }
            // nothing was asked of whoever let go of it, so no sheet is open that could say it
            self.over = None;
        }
        if self.pasting.was_told(act.id) {
            self.pasting.refused = why;
            return;
        }
        if let Some(why) = why {
            self.refuses(why);
        }
    }

    pub(crate) fn says(&mut self, words: impl Into<String>, back: Vec<BulkStep>) {
        self.said = Some(Said {
            words: words.into(),
            is_refusal: false,
            back,
        });
    }

    pub(crate) fn refuses(&mut self, why: impl Into<String>) {
        self.said = Some(Said {
            words: why.into(),
            is_refusal: true,
            back: Vec::new(),
        });
    }

    /// Undoes what was said last.
    pub(crate) fn puts_it_back(&mut self, cx: &mut Context<Self>) {
        if let Some(said) = self.said.take() {
            self.sends(said.back, Then::Nothing, cx);
        }
    }
}
