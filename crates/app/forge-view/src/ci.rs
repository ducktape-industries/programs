//! Checks that have not run: whether the open change holds workflow files that started nothing, as
//! the program in the `ci` role answers, why, and the press that starts them. A network with no
//! program in that role shows nothing of it.
use forge_ci_contract::{Contract as ForgeCi, Op, Reply, Unstarted, ask};
use policy_view::item;
use view::Ended;
use view::methods::{Call, NamedQuery, NamedSubmit, decode};
use view::prelude::*;

use crate::state::{ChangeTab, Forge, Scope, change_key};
use crate::words;

#[derive(Default)]
pub(crate) struct Ci {
    asked: Option<Asked>,
    unstarted: Reread<Option<NotRun>>,
    waits_for_a_push: Option<Asked>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    repo: String,
    change: u64,
    head: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NotRun {
    program: String,
    why: Unstarted,
}

pub(crate) struct Shown {
    pub said: String,
    pub press: Option<&'static str>,
}

impl Asked {
    fn ask(&self) -> ask::Unstarted {
        ask::Unstarted {
            repo: self.repo.clone(),
            change: self.change,
        }
    }
}

async fn not_run(host: Host, ask: ask::Unstarted) -> Result<Option<NotRun>, Error> {
    let filled = host.query(programs_contract::ask::Filled).await?;
    let mut filled = filled.into_iter();
    let ci = filled.find(|filled| filled.role == forge_ci_contract::ROLE);
    let Some(program) = ci.map(|ci| ci.program) else {
        return Ok(None);
    };
    let call = Call::query(program.clone(), ask);
    let answered = host.ask::<NamedQuery>(call).await?;
    match decode::<Reply>(&answered) {
        Ok(Reply::Unstarted(why)) => Ok(why.map(|why| NotRun { program, why })),
        Ok(_) => Err(view::host::malformed(
            say!(unstarted_answered_as_another_query).to_owned(),
        )),
        Err(why) => Err(view::host::malformed(why)),
    }
}

fn runs_started(ended: &Ended) -> Option<u64> {
    match ended {
        Ended::Applied(output) => decode(output).ok(),
        _ => None,
    }
}

impl Forge {
    pub(crate) fn shows_checks(&self) -> bool {
        self.touch || self.nav.change_tab == ChangeTab::Conversation
    }

    fn ci_question(&self) -> Option<Asked> {
        let change = self.nav.change.filter(|_| self.shows_checks())?;
        Some(Asked {
            repo: self.nav.repo.clone()?,
            change,
            head: self.own_head()?.clone(),
        })
    }

    pub(crate) fn settle_ci(&mut self, cx: &mut Context<Self>) {
        let question = self.ci_question();
        if self.ci.asked != question {
            self.ci.asked = question;
            self.ci.unstarted = Reread::default();
        }
        if matches!(*self.ci.unstarted, Loadable::Idle) {
            self.read_unstarted(cx);
        }
    }

    fn read_unstarted(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.ci.asked.clone() else {
            return;
        };
        cx.reread_then(
            self,
            |forge| &mut forge.ci.unstarted,
            move |_, reading| not_run(reading.host(), asked.ask()),
            Self::read_unstarted,
            |forge, cx| {
                if let Loadable::Failed(refusal) = &*forge.ci.unstarted {
                    cx.log_refused("whether a change's checks ran", refusal);
                }
            },
        );
    }

    pub(crate) fn is_ci_read(&self) -> bool {
        let is_reading = matches!(*self.ci.unstarted, Loadable::Idle | Loadable::Loading(_));
        self.ci.asked.is_none() || !is_reading
    }

    fn not_run(&self) -> Option<&NotRun> {
        self.ci.unstarted.ready()?.as_ref()
    }

    pub(crate) fn ci_shown(&self) -> Option<Shown> {
        let question = self.ci_question()?;
        let answers_it = self.ci.asked.as_ref() == Some(&question);
        if let Some(not_run) = self.not_run().filter(|_| answers_it) {
            return Some(match not_run.why {
                Unstarted::Off => self.ci_off(),
                Unstarted::Missed => self.checks_missed(),
                Unstarted::Other(_) => Shown {
                    said: say!(checks_of_this_change_have).to_owned(),
                    press: None,
                },
            });
        }
        let pressed_for_nothing = self.ci.waits_for_a_push.as_ref() == Some(&question);
        let waits = pressed_for_nothing && !self.has_checks(&question.head);
        waits.then(|| Shown {
            said: say!(ci_is_on_it_begins).to_owned(),
            press: None,
        })
    }

    fn has_checks(&self, commit: &str) -> bool {
        let query = self.statuses_query(commit);
        match query.and_then(|query| self.ready(&query)) {
            Some(forge_contract::Reply::Statuses { page, .. }) => !page.items.is_empty(),
            _ => false,
        }
    }

    fn ci_off(&self) -> Shown {
        match self.may_configure() {
            true => Shown {
                said: say!(workflow_files_are_here_but).to_owned(),
                press: Some(say!(turn_on)),
            },
            false => Shown {
                said: words::ci_off_for(&self.who_may_configure()),
                press: None,
            },
        }
    }

    fn checks_missed(&self) -> Shown {
        match self.may_change_repo() {
            true => Shown {
                said: say!(checks_of_this_change_have).to_owned(),
                press: Some(say!(start_checks)),
            },
            false => Shown {
                said: say!(checks_of_this_change_have_not).to_owned(),
                press: None,
            },
        }
    }

    fn who_may_configure(&self) -> String {
        match (self.recorded_policy(), self.repo()) {
            (Some(standing), _) => item::about(&standing, self.reader().as_ref()),
            (None, Some((info, _))) => words::only(&self.principal_name(&info.repo.owner)),
            (None, None) => words::only(say!(its_owner)),
        }
    }

    pub(crate) fn start_what_did_not_run(&mut self, cx: &mut Context<Self>) {
        let (Some(asked), Some(not_run)) = (self.ci.asked.clone(), self.not_run().cloned()) else {
            return;
        };
        let scope = Scope::Change(change_key(&asked.repo, asked.change));
        if self.busy(&scope) {
            return;
        }
        let Asked { repo, change, .. } = asked.clone();
        let (op, pressed) = match not_run.why {
            Unstarted::Off => {
                let change = Some(change);
                (Op::Enroll { repo, change }, say!(turning_on_ci))
            }
            Unstarted::Missed => (Op::Start { repo, change }, say!(starting_checks)),
            Unstarted::Other(_) => return,
        };
        let id = self.issue(scope, None, pressed, cx);
        let call = Call::op::<ForgeCi>(not_run.program.clone(), &op);
        let (host, program) = (cx.host(), not_run.program.clone());
        let work = async move {
            let answer = host.ask::<NamedSubmit>(call).await;
            host.ended(&program, answer).await
        };
        cx.hear(work, move |forge, ended, cx| {
            cx.notify();
            let started = runs_started(&ended);
            if !forge.settle(id, &ended) {
                return;
            }
            let turned_on = not_run.why == Unstarted::Off;
            let nothing_to_start = turned_on.then_some(started) == Some(Some(0));
            let is_open = forge.ci.asked.as_ref() == Some(&asked);
            forge.ci.waits_for_a_push.take_if(|waits| *waits == asked);
            if nothing_to_start {
                forge.ci.waits_for_a_push = Some(asked);
            }
            if is_open {
                forge.ci.unstarted = Loadable::Ready(None).into();
                forge.read_unstarted(cx);
            }
        })
        .detach();
    }
}
