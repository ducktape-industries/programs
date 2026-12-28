//! The one form open over the accounts, kept apart so that an answer lands on the form that asked: a
//! write already sent says how it ended on the form, or on the page once that form is closed. A step
//! of a sign-in leaves it open, and it goes on as model tells what came of the step.
use serde::{Deserialize, Serialize};
use view::methods::{LinkCatch, Submit};
use view::prelude::*;
use view::{Ended, Entity, WeakEntity};

use crate::accounts::{Adding, Press, Problem, Served, Then, said, sealed};
use crate::unseen::News;
use crate::{Models, OnRow, Picked, Picking, ui};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Form {
    pub asks: Asks,
    #[serde(skip)]
    pub problem: Option<Problem>,
    #[serde(skip)]
    pub sending: Option<Sending>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Asks {
    Add(Box<Adding>),
    /// The account, the name typed for it and the one it had as the form opened.
    #[serde(skip)]
    Rename(model_contract::Registered, TextField, String),
    #[serde(skip)]
    Remove(model_contract::Registered),
}

impl Default for Asks {
    fn default() -> Self {
        Asks::Add(Box::default())
    }
}

pub(crate) enum Sending {
    Sealing {
        _sealed: Task<()>,
    },
    Write,
    /// A step of a sign-in ran, and the sign-in is read again.
    Reading,
}

/// Where a write was asked for, which is where its end is said.
pub(crate) enum AskedBy {
    Form(WeakEntity<Form>),
    Row(model_contract::Registered),
}

fn numbered(output: &[u8]) -> Result<u64, String> {
    borsh::from_slice(output).map_err(|_| "Model answered no sign-in's number.".to_owned())
}

fn refused_as_gone(ended: &Ended) -> bool {
    matches!(ended, Ended::Refused(refusal) if refusal.code == program::code::NOT_FOUND)
}

pub(crate) fn is_passing(form: &Option<Entity<Form>>) -> bool {
    let adds = |form: &Entity<Form>| matches!(form.get().asks, Asks::Add(_));
    !form.as_ref().is_some_and(adds)
}

impl Form {
    fn press(&mut self, press: Press, served: &Served, me: Option<u64>) -> Then {
        let is_a_refusal = matches!(press, Press::Returned(Err(_)));
        if self.sending.is_some() && !is_a_refusal {
            return Then::Stay;
        }
        let Asks::Add(adding) = &mut self.asks else {
            return Then::Stay;
        };
        self.problem = None;
        match adding.press(press, served, me) {
            Ok(then) => then,
            Err(problem) => {
                self.problem = Some(problem);
                Then::Stay
            }
        }
    }

    fn stopped(&mut self, problem: String) {
        self.sending = None;
        self.problem = Some(problem.into());
    }

    /// Takes what was read of its sign-in, and says whether the account is in the pool.
    fn told(&mut self, served: &Served) -> bool {
        self.sending
            .take_if(|sending| matches!(sending, Sending::Reading));
        let Asks::Add(adding) = &mut self.asks else {
            return false;
        };
        let Some(number) = adding.sign_in else {
            return false;
        };
        if let Loadable::Failed(refusal) = &*served.sign_ins {
            self.problem = Some(design::sentence(refusal).into());
        }
        match served.ended(number) {
            Some(Ok(())) => true,
            Some(Err(why)) => {
                adding.sign_in_is_over();
                self.problem = Some(why.into());
                false
            }
            None => false,
        }
    }

    /// Why it does not go on, where no field says it: its last press, or its sign-in's node.
    pub(crate) fn refused(&self, served: &Served) -> Option<String> {
        match (&self.problem, &self.asks) {
            (Some(Problem::Told(words)), _) => Some(words.clone()),
            (None, Asks::Add(adding)) => adding.refused(served),
            _ => None,
        }
    }

    pub(crate) fn is_busy(&self, served: &Served) -> bool {
        let waits = matches!(&self.asks, Asks::Add(adding) if adding.waits_for_its_node(served));
        self.sending.is_some() | waits
    }

    fn write(&self) -> Option<model_contract::Op> {
        match &self.asks {
            _ if self.sending.is_some() => None,
            Asks::Add(_) => None,
            Asks::Rename(account, name, _) => Some(model_contract::Op::Label {
                account: account.clone(),
                label: name.text().trim().to_owned(),
            }),
            Asks::Remove(account) => Some(model_contract::Op::Remove {
                provider: account.provider.clone(),
                name: account.name.clone(),
            }),
        }
    }
}

impl Models {
    pub(crate) fn open_form(&mut self, asks: Asks, cx: &mut Context<Self>) {
        self.put_refusals_away();
        self.news = None;
        self.form = Some(cx.new(|_| Form {
            asks,
            ..Form::default()
        }));
        cx.notify();
    }

    pub(crate) fn close_form(&mut self, cx: &mut Context<Self>) {
        if self.form.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn sign_in_again(
        &mut self,
        account: model_contract::Account,
        cx: &mut Context<Self>,
    ) {
        let row = self.registration_of(&account);
        match Adding::again(account, &self.served) {
            Ok(adding) => self.open_form(Asks::Add(Box::new(adding)), cx),
            Err(problem) => {
                self.put_refusals_away();
                match row {
                    Some(row) => self.row_answers(row).refused = Some(problem),
                    None => self.problem = Some(problem),
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        let then = form.update(cx, |form, cx| {
            cx.notify();
            form.press(press, &self.served, self.me)
        });
        match then {
            Then::Stay => {}
            Then::Open(url) => cx.host().open_link(&url),
            Then::Catch(ask) => {
                let caught = cx.host().ask::<LinkCatch>(ask);
                let catching = cx.land(caught, |view, caught, cx| {
                    view.press(Press::Returned(caught.map_err(said)), cx);
                });
                self.with_adding(cx, |adding, _| adding.catching = Some(catching));
            }
            Then::Write(op) => self.step(op, form.downgrade(), cx),
            Then::Seal(key) => {
                let host = cx.host();
                let sealed = cx.hear(sealed(host, *key), |view, sealed, cx| {
                    view.sealed(sealed, cx);
                });
                form.update(cx, |form, _| {
                    form.sending = Some(Sending::Sealing { _sealed: sealed });
                });
            }
        }
    }

    fn sealed(&mut self, sealed: Result<model_contract::Op, String>, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        match sealed {
            Ok(op) => self.write(op, AskedBy::Form(form.downgrade()), cx),
            Err(problem) => form.update(cx, |form, cx| {
                form.stopped(problem);
                cx.notify();
            }),
        }
    }

    fn sending(&mut self, form: &WeakEntity<Form>, cx: &mut Context<Self>) {
        self.problem = None;
        let _ = form.update(cx, |form, cx| {
            form.problem = None;
            form.sending = Some(Sending::Write);
            cx.notify();
        });
    }

    fn send(
        &mut self,
        op: model_contract::Op,
        cx: &mut Context<Self>,
        each: impl FnOnce(&mut Self, Ended, &mut Context<Self>) + 'static,
    ) {
        let host = cx.host();
        let ended = async move {
            let answer = host.ask::<Submit<model_contract::Contract>>(op).await;
            host.ended(model_contract::PROGRAM, answer).await
        };
        cx.hear(ended, each).detach();
        cx.notify();
    }

    fn step(&mut self, op: model_contract::Op, form: WeakEntity<Form>, cx: &mut Context<Self>) {
        self.sending(&form, cx);
        let opens = matches!(op, model_contract::Op::OpenSignIn { .. });
        self.send(op, cx, move |view, ended, cx| {
            let stepped = match (design::ended(&ended), ended) {
                (Some(problem), _) => Err(problem),
                (None, Ended::Applied(number)) if opens => numbered(&number).map(Some),
                (None, _) => Ok(None),
            };
            view.stepped(form.upgrade(), stepped, cx);
        });
    }

    fn stepped(
        &mut self,
        form: Option<Entity<Form>>,
        stepped: Result<Option<u64>, String>,
        cx: &mut Context<Self>,
    ) {
        match (form, stepped) {
            (Some(form), Ok(opened)) => {
                form.update(cx, |form, cx| {
                    form.sending = Some(Sending::Reading);
                    if let Asks::Add(adding) = &mut form.asks {
                        adding.sign_in = opened.or(adding.sign_in);
                    }
                    cx.notify();
                });
                self.read_sign_ins(cx);
            }
            (Some(form), Err(problem)) => form.update(cx, |form, cx| {
                form.stopped(problem);
                cx.notify();
            }),
            (None, Err(problem)) => self.problem = Some(problem),
            (None, Ok(_)) => {}
        }
        cx.notify();
    }

    pub(crate) fn is_signing_in(&self) -> bool {
        let form = self.form.as_ref().map(Entity::get);
        form.is_some_and(|form| match &form.asks {
            Asks::Add(adding) => adding.sign_in.is_some(),
            Asks::Rename(..) | Asks::Remove(_) => false,
        })
    }

    pub(crate) fn sign_in_told(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        let is_in_the_pool = form.update(cx, |form, cx| {
            cx.notify();
            form.told(&self.served)
        });
        if is_in_the_pool {
            self.done(&form, cx);
        }
    }

    fn done(&mut self, form: &Entity<Form>, cx: &mut Context<Self>) {
        self.news = Some(News::Done(form.get().done()));
        self.form = None;
        cx.notify();
    }

    pub(crate) fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        if self.stands_already(&form.get().asks) {
            return self.close_form(cx);
        }
        let op = form.get().write();
        if let Some(op) = op {
            self.write(op, AskedBy::Form(form.downgrade()), cx);
        }
    }

    /// Whether nothing is left to send: a name left as it opened, or an account gone already.
    fn stands_already(&self, asks: &Asks) -> bool {
        match asks {
            Asks::Add(_) => false,
            Asks::Rename(_, name, opened) => name.text().trim() == opened,
            Asks::Remove(account) => self.told(account).is_none(),
        }
    }

    /// Puts away what was said already. A press still on its way says how it ended when it has.
    fn put_refusals_away(&mut self) {
        self.problem = None;
        for row in &mut self.on_rows {
            row.refused = None;
        }
        self.on_rows.retain(|row| row.sent > 0);
    }

    fn row_answers(&mut self, account: model_contract::Registered) -> &mut OnRow {
        let held = self.on_rows.iter().position(|row| row.account == account);
        let at = held.unwrap_or_else(|| {
            self.on_rows.push(OnRow {
                account,
                sent: 0,
                refused: None,
            });
            self.on_rows.len() - 1
        });
        &mut self.on_rows[at]
    }

    pub(crate) fn write(
        &mut self,
        op: model_contract::Op,
        asked_by: AskedBy,
        cx: &mut Context<Self>,
    ) {
        match &asked_by {
            AskedBy::Row(account) => {
                self.put_refusals_away();
                self.row_answers(account.clone()).sent += 1;
            }
            AskedBy::Form(form) => self.sending(form, cx),
        }
        let removes = matches!(op, model_contract::Op::Remove { .. });
        self.send(op, cx, move |view, ended, cx| {
            let gone_already = removes && refused_as_gone(&ended);
            let problem = match gone_already {
                true => None,
                false => design::ended(&ended),
            };
            view.written(asked_by, problem, cx);
        });
    }

    fn written(&mut self, asked_by: AskedBy, problem: Option<String>, cx: &mut Context<Self>) {
        match asked_by {
            AskedBy::Row(account) => self.written_from_a_row(account, problem),
            AskedBy::Form(form) => self.written_from_a_form(form.upgrade(), problem, cx),
        }
        self.read_held(cx);
        cx.notify();
    }

    fn written_from_a_row(&mut self, account: model_contract::Registered, problem: Option<String>) {
        let row = self.row_answers(account);
        row.sent -= 1;
        row.refused = problem.or(row.refused.take());
        (self.on_rows).retain(|row| (row.sent > 0) | row.refused.is_some());
    }

    fn written_from_a_form(
        &mut self,
        form: Option<Entity<Form>>,
        problem: Option<String>,
        cx: &mut Context<Self>,
    ) {
        match (form, problem) {
            (Some(form), Some(problem)) => form.update(cx, |form, cx| {
                form.stopped(problem);
                cx.notify();
            }),
            (Some(form), None) => self.done(&form, cx),
            (None, Some(problem)) => self.problem = Some(problem),
            (None, None) => {}
        }
    }

    pub(crate) fn with_adding<R>(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Adding, &Served) -> R,
    ) -> Option<R> {
        let form = self.form.clone()?;
        form.update(cx, |form, cx| {
            let Asks::Add(adding) = &mut form.asks else {
                return None;
            };
            cx.notify();
            Some(change(adding, &self.served))
        })
    }

    pub(crate) fn toggle_picker(&mut self, picked: Picked, cx: &mut Context<Self>) {
        let is_open = self.with_adding(cx, |adding, served| {
            let open = adding.picking.as_ref().map(|picking| picking.picked);
            let is_open = open == Some(picked);
            if !is_open {
                adding.open_picker(picked, served);
            }
            is_open
        });
        if is_open == Some(true) {
            self.close_picker(cx);
        }
    }

    pub(crate) fn place_picker(
        &mut self,
        trigger: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placed = self.with_adding(cx, |adding, _| {
            let picking = adding.picking.as_mut()?;
            let is_news = picking.over.is_none();
            picking.over.get_or_insert(trigger);
            is_news.then_some(picking.picked)
        });
        if let Some(picked) = placed.flatten() {
            window.focus(design::picker_search(ui::picker_id(picked)));
        }
    }

    pub(crate) fn move_in_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        self.with_adding(cx, |adding, _| {
            if let Some(picking) = &mut adding.picking {
                picking.active = index;
            }
        });
    }

    /// Whether one was open.
    pub(crate) fn close_picker(&mut self, cx: &mut Context<Self>) -> bool {
        let closed = self.with_adding(cx, |adding, _| adding.picking.take());
        closed.flatten().is_some()
    }
}

impl Adding {
    fn open_picker(&mut self, picked: Picked, served: &Served) {
        let place = match picked {
            Picked::Provider => {
                let chosen = self.offered(served).map(|offered| &offered.provider);
                let providers = served.providers();
                let mut providers = providers.iter();
                providers.position(|at| Some(&at.provider) == chosen)
            }
            Picked::Node => {
                let chosen = self.chosen_node(served);
                let nodes = self.nodes(served);
                nodes.iter().position(|node| Some(node) == chosen.as_ref())
            }
        };
        let active = place.unwrap_or_default();
        self.search.reset("");
        self.choices.scroll_to_item(active, ScrollStrategy::Nearest);
        self.picking = Some(Picking {
            picked,
            over: None,
            active,
        });
    }
}
