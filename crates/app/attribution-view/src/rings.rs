//! What an account chose of what notifies it: how much of the messages, in three steps, and which programs it
//! turned off, each as it is kept or on its way there.
use std::collections::BTreeMap;

use futures::future::join_all;
use messaging_trait::reasons::{HERE, LISTEN, THREAD};
use notifications_contract::{Contract as Attribution, Op, PROGRAM, ProgramId, Teller, ask};
use notifier_trait::Reason;
use view::Task;
use view::host::Ended;
use view::methods::Submit;
use view::prelude::*;

use crate::Alerts;

/// How much rings, each step holding the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Called,
    Answers,
    Everything,
}

impl Step {
    pub(crate) const ALL: [Step; 3] = [Self::Called, Self::Answers, Self::Everything];

    fn reasons(self) -> Vec<Reason> {
        let names: &[&str] = match self {
            Self::Called => &[],
            Self::Answers => &[THREAD],
            Self::Everything => &[HERE, LISTEN, THREAD],
        };
        let named = names.iter().map(|name| Reason::Defined((*name).into()));
        named.collect()
    }

    fn of(kept: &[Reason]) -> Option<Self> {
        Self::ALL.into_iter().find(|step| {
            let reasons = step.reasons();
            reasons.len() == kept.len() && reasons.iter().all(|reason| kept.contains(reason))
        })
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Called => "called",
            Self::Answers => "answers",
            Self::Everything => "everything",
        }
    }
}

/// A program that has notified somebody here, by the name its people know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notifies {
    pub(crate) name: String,
    pub(crate) rings: bool,
    pub(crate) quiet: bool,
}

/// What is said in rooms and beside things, by whichever program keeps it, and why else than by a call the
/// account is told of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Messages {
    pub(crate) program: ProgramId,
    pub(crate) reasons: Vec<Reason>,
    pub(crate) quiet: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) messages: Option<Messages>,
    pub(crate) others: BTreeMap<ProgramId, Notifies>,
}

impl Kept {
    async fn read(host: Host, account: u64) -> Result<Self, Error> {
        let asked = host.query_all(move |page| ask::Alerts { account, page });
        let tellers = host.query_all(move |page| ask::Tellers { account, page });
        let messaging = host.seated(messaging_trait::NAME);
        let (asked, tellers, messaging) = futures::try_join!(asked, tellers, messaging)?;
        let tellers = tellers.into_iter().filter_map(|teller| teller.read());
        let (of_messages, others): (Vec<Teller>, Vec<Teller>) =
            tellers.partition(|teller| messaging.as_ref() == Some(&teller.program));
        let messages = messaging.map(|program| Messages {
            quiet: of_messages.iter().any(|teller| teller.quiet),
            reasons: (asked.into_iter())
                .filter(|asked| asked.program == program)
                .map(|asked| asked.reason)
                .collect(),
            program,
        });
        let others = join_all(others.into_iter().map(|teller| named(&host, teller))).await;
        Ok(Self {
            messages,
            others: others.into_iter().collect(),
        })
    }

    fn quiets(&self, program: &ProgramId) -> bool {
        let messages = self.messages.as_ref();
        let of_messages = messages.filter(|messages| messages.program == *program);
        match of_messages {
            Some(messages) => messages.quiet,
            None => self.others.get(program).is_some_and(|other| other.quiet),
        }
    }

    fn turned(&mut self, program: &ProgramId, quiet: bool) {
        let messages = self.messages.as_mut();
        let of_messages = messages.filter(|messages| messages.program == *program);
        match of_messages {
            Some(messages) => messages.quiet = quiet,
            None => {
                if let Some(other) = self.others.get_mut(program) {
                    other.quiet = quiet;
                }
            }
        }
    }
}

async fn named(host: &Host, teller: Teller) -> (ProgramId, Notifies) {
    let Teller {
        program,
        rings,
        quiet,
    } = teller;
    let title = view::schema::program_title(host, &program).await;
    let last_of_its_id = || program.rsplit('/').next().unwrap_or(&program).to_owned();
    let name = title.unwrap_or_else(last_of_its_id);
    let notifies = Notifies { name, rings, quiet };
    (program, notifies)
}

/// What the account chose, what is on its way there, and why the last choice of a program stopped.
#[derive(Default)]
pub(crate) struct Rings {
    pub(crate) kept: Reread<Kept>,
    pub(crate) at: Option<usize>,
    sending: Option<(Step, Task<()>)>,
    turning: BTreeMap<ProgramId, (bool, Task<()>)>,
    pub(crate) problem: Option<(ProgramId, String)>,
}

impl Rings {
    pub(crate) fn step(&self) -> Option<Step> {
        let sent = self.sending.as_ref().map(|(step, _)| *step);
        sent.or_else(|| Step::of(&self.kept.ready()?.messages.as_ref()?.reasons))
    }

    pub(crate) fn quiets(&self, program: &ProgramId) -> bool {
        let sent = self.turning.get(program).map(|(quiet, _)| *quiet);
        let kept = || self.kept.ready().is_some_and(|kept| kept.quiets(program));
        sent.unwrap_or_else(kept)
    }
}

async fn sent(host: Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<Attribution>>(op).await;
    host.ended(PROGRAM, answer).await
}

impl Alerts {
    pub(crate) fn read_rings(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            self.rings.kept = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.rings.kept,
            move |_, reading| Kept::read(reading.host(), account),
            Self::read_rings,
        );
    }

    pub(crate) fn stand_at_step(&mut self, index: usize, cx: &mut Context<Self>) {
        self.rings.at = Some(index);
        cx.notify();
    }

    pub(crate) fn pick_step(&mut self, step: Step, cx: &mut Context<Self>) {
        let messages = self.rings.kept.ready();
        let Some(messages) = messages.and_then(|kept| kept.messages.as_ref()) else {
            return;
        };
        let stands = self.rings.step() == Some(step);
        if stands | self.rings.sending.is_some() {
            return;
        }
        let program = messages.program.clone();
        let op = Op::AlertMeOf {
            program: program.clone(),
            reasons: step.reasons(),
        };
        let host = cx.host();
        let sending = cx.hear(sent(host, op), move |view: &mut Self, ended, cx| {
            view.rings.sending = None;
            view.heard(&program, &ended, cx, |kept| {
                if let Some(messages) = &mut kept.messages {
                    messages.reasons = step.reasons();
                }
            });
        });
        self.rings.sending = Some((step, sending));
        self.rings.problem = None;
        self.rings.at = None;
        cx.notify();
    }

    pub(crate) fn turn(&mut self, program: ProgramId, cx: &mut Context<Self>) {
        if self.rings.turning.contains_key(&program) {
            return;
        }
        let quiet = !self.rings.quiets(&program);
        let op = Op::KeepQuiet {
            program: program.clone(),
            quiet,
        };
        let turned = program.clone();
        let host = cx.host();
        let turning = cx.hear(sent(host, op), move |view: &mut Self, ended, cx| {
            view.rings.turning.remove(&turned);
            view.heard(&turned, &ended, cx, |kept| kept.turned(&turned, quiet));
        });
        self.rings.turning.insert(program, (quiet, turning));
        self.rings.problem = None;
        cx.notify();
    }

    fn heard(
        &mut self,
        program: &ProgramId,
        ended: &Ended,
        cx: &mut Context<Self>,
        keep: impl FnOnce(&mut Kept),
    ) {
        match design::ended(ended) {
            None => {
                if let Some(kept) = self.rings.kept.ready_mut() {
                    keep(kept);
                }
                self.results.say(say!(saved));
            }
            Some(_) if ended.is_declined() => {}
            Some(said) => self.rings.problem = Some((program.clone(), said)),
        }
        cx.notify();
    }
}
