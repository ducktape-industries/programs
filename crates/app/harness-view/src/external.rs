//! An agent its manager runs elsewhere. Its account and whom it answers are identity's. A form
//! holds the write it asked for only until the person leaves it; the notice hears every end.
use std::rc::Rc;

use identity_role::{Answering, Change, Op, Ownership, Party, act};
use ownership_role::Party as Owner;
use policy_view::item::Found;
use view::prelude::*;

use crate::sends::{self, Sent, Undone};
use crate::{Agents, Screen};

#[derive(Default)]
pub(crate) struct Form {
    pub connecting: bool,
    pub name: TextField,
    pub key: TextField,
    pub person: TextField,
    pub listing: bool,
    pub missing_name: bool,
    pub wrong_key: bool,
    pub answer: Option<Answering>,
    sent: Option<Rc<Sent>>,
    finding: Option<Task<()>>,
    pub found: Option<Result<(Party, String), String>>,
}

impl Form {
    fn clear_people(&mut self) {
        self.listing = false;
        self.person = TextField::default();
        self.finding = None;
        self.found = None;
    }

    pub fn looking(&self) -> bool {
        self.finding.is_some()
    }
}

fn requested(agent: u64, text: &str) -> Option<act::AddKey> {
    let bytes = design::unhex(text.trim())?;
    let Op::AddKey {
        scheme,
        label,
        consent,
    } = abi::decode(&bytes).ok()?
    else {
        return None;
    };
    (consent.account == agent).then_some(act::AddKey {
        scheme,
        label,
        consent,
    })
}

async fn find(host: Host, typed: String) -> Result<(Party, String), String> {
    let found = policy_view::item::find(host, typed)
        .await
        .map_err(|why| design::sentence(&why))?;
    match found {
        Found::Party(Owner::Account(number), name) => Ok((Party::Account(number), name)),
        Found::Party(Owner::Program(program), name) => Ok((Party::Program(program), name)),
        Found::Several => Err(say!(more_than_one_account_has).to_owned()),
        _ => Err(say!(no_account_or_program_has).to_owned()),
    }
}

impl Agents {
    pub(crate) fn create_external(&mut self, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        let name = self.external.name.text().trim().to_owned();
        if name.is_empty() {
            self.external.missing_name = true;
            return cx.notify();
        }
        let (sent, host) = self.acts(say!(creating_name, name), None, cx);
        self.external.sent = Some(sent.clone());
        let work = async move {
            let make = act::MakeAgent {
                name,
                manager: None,
                changes: Vec::new(),
            };
            let bytes = sends::by_trait(&host, make).await?;
            view::methods::decode::<u64>(&bytes)
                .map_err(|_| Undone::Because(say!(no_account_number_came_back).to_owned()))
        };
        cx.hear(work, move |view, ended, cx| {
            let here = sends::ends(&mut view.external.sent, &sent);
            let created = ended.as_ref().ok().copied();
            view.act_ended(&sent, ended.err(), cx);
            if let Some(agent) = created.filter(|_| here) {
                view.draft = Default::default();
                view.go(Screen::Agent(agent), cx);
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn add_key(&mut self, agent: u64, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        let Some(request) = requested(agent, &self.external.key.text()) else {
            self.external.wrong_key = true;
            return cx.notify();
        };
        let (sent, host) = self.acts(say!(adding_key, name = self.agent_name(agent)), None, cx);
        self.external.sent = Some(sent.clone());
        let work = async move { sends::by_trait(&host, request).await };
        cx.hear(work, move |view, ended, cx| {
            let here = sends::ends(&mut view.external.sent, &sent);
            let added = here && ended.is_ok();
            if added {
                view.external.key = TextField::default();
            }
            view.act_ended(&sent, ended.err(), cx);
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn locate(&mut self, change: &view::wire::TextChange, cx: &mut Context<Self>) {
        self.external.finding = None;
        self.external.found = None;
        let word = change.text.trim();
        let complete = !word.is_empty() && change.preedit.is_none();
        if complete {
            let work = find(cx.host(), word.to_owned());
            self.external.finding = Some(cx.hear(work, |view, found, cx| {
                view.external.finding = None;
                view.external.found = Some(found);
                cx.notify();
            }));
        }
        cx.notify();
    }

    pub(crate) fn pick_answers(
        &mut self,
        agent: u64,
        choice: Option<Ownership>,
        cx: &mut Context<Self>,
    ) {
        if self.acting.is_some() {
            return;
        }
        let Some(choice) = choice else {
            self.external.listing = true;
            return cx.notify();
        };
        let same = self
            .detail()
            .data
            .ready()
            .is_some_and(|detail| detail.ownership() == &choice);
        if same {
            self.external.clear_people();
            cx.notify();
        } else {
            self.change_answers(agent, Answering::Whole(choice), cx);
        }
    }

    pub(crate) fn add_party(&mut self, agent: u64, cx: &mut Context<Self>) {
        let Some(Ok((party, _))) = self.external.found.clone() else {
            return;
        };
        let anyone = self
            .detail()
            .data
            .ready()
            .is_some_and(|detail| detail.ownership() == &Ownership::Anyone);
        let add = match anyone {
            true => Answering::NarrowedTo(party),
            false => Answering::One {
                party,
                answered: true,
            },
        };
        self.change_answers(agent, add, cx);
    }

    pub(crate) fn change_answers(&mut self, agent: u64, answer: Answering, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        let (sent, host) = self.acts(say!(saving_name, name = self.agent_name(agent)), None, cx);
        self.external.sent = Some(sent.clone());
        self.external.answer = Some(answer.clone());
        let work = async move {
            let changes = vec![Change::Answers(answer)];
            sends::by_trait(
                &host,
                act::SetAccount {
                    account: agent,
                    changes,
                },
            )
            .await
        };
        cx.hear(work, move |view, ended, cx| match ended {
            Ok(_) => cx
                .once_read_anew(move |view, cx| view.answers_ended(&sent, None, cx))
                .detach(),
            Err(undone) => view.answers_ended(&sent, Some(undone), cx),
        })
        .detach();
        cx.notify();
    }

    fn answers_ended(&mut self, sent: &Rc<Sent>, undone: Option<Undone>, cx: &mut Context<Self>) {
        if sends::ends(&mut self.external.sent, sent) {
            let answer = self.external.answer.take();
            let removed = matches!(
                answer,
                Some(Answering::One {
                    answered: false,
                    ..
                })
            );
            if undone.is_none() & !removed {
                self.external.clear_people();
            }
        }
        self.act_ended(sent, undone, cx);
    }
}
