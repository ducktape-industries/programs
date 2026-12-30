//! What rings the account beside what calls it: the three steps Notifications offers, each the reasons
//! of whichever program keeps what is said that the notifications role alerts it of (`AlertMeOf`), read
//! there and sent there.
use messaging_trait::reasons::{HERE, LISTEN, THREAD};
use notifications_trait::{act, ask};
use notifier_trait::Reason;
use view::Task;
use view::host::Ended;
use view::prelude::*;

use crate::Settings;
use crate::state::Section;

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

/// What the account asked for, the step on its way there, and why the last one stopped.
#[derive(Default)]
pub(crate) struct Rings {
    pub(crate) kept: Reread<Vec<Reason>>,
    pub(crate) at: Option<usize>,
    sending: Option<(Step, Task<()>)>,
    pub(crate) problem: Option<String>,
}

impl Rings {
    pub(crate) fn step(&self) -> Option<Step> {
        let sent = self.sending.as_ref().map(|(step, _)| *step);
        sent.or_else(|| Step::of(self.kept.ready()?))
    }
}

impl Settings {
    pub(crate) fn read_rings(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            self.rings.kept = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.rings.kept,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let asked = host.query_all(move |page| ask::Alerts { account, page });
                    let messaging = host.seated(messaging_trait::NAME);
                    let (asked, messaging) = futures::try_join!(asked, messaging)?;
                    let of_messages = (asked.into_iter())
                        .filter(|asked| messaging.as_ref() == Some(&asked.program));
                    Ok(of_messages.map(|asked| asked.reason).collect())
                }
            },
            Self::read_rings,
        );
    }

    pub(crate) fn rings_reseated(&mut self, cx: &mut Context<Self>) {
        self.rings.kept = Reread::default();
        if self.section == Section::Notifications {
            self.read_rings(cx);
        }
    }

    pub(crate) fn stand_at_step(&mut self, index: usize, cx: &mut Context<Self>) {
        self.rings.at = Some(index);
        cx.notify();
    }

    pub(crate) fn pick_step(&mut self, step: Step, cx: &mut Context<Self>) {
        let stands = self.rings.step() == Some(step);
        if stands | self.rings.sending.is_some() {
            return;
        }
        let host = cx.host();
        let sent = async move {
            let program = match host.seat(messaging_trait::NAME).await {
                Ok(program) => program,
                Err(refusal) => return Ended::Unsent(refusal),
            };
            let reasons = step.reasons();
            host.act(act::AlertMeOf { program, reasons }).await
        };
        let sending = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.rings.sending = None;
            match design::ended(&ended) {
                None => {
                    if let Some(kept) = view.rings.kept.ready_mut() {
                        *kept = step.reasons();
                    }
                    view.results.say(say!(saved));
                }
                Some(_) if ended.is_declined() => {}
                said => view.rings.problem = said,
            }
            cx.notify();
        });
        self.rings.sending = Some((step, sending));
        self.rings.problem = None;
        self.rings.at = None;
        cx.notify();
    }
}
