//! The one form open over the accounts, kept apart so that an answer lands on the form that asked:
//! closing it ends what it was asking, and a write already sent says how it ended on the form, or on
//! the page once that form is closed.
use serde::{Deserialize, Serialize};
use view::methods::{LinkCatch, Submit};
use view::prelude::*;
use view::{Ended, Entity, WeakEntity};

use crate::accounts::{Adding, Login, Press, Problem, Served, Stepped, Then, said, stepped};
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
    Step { _asked: Task<()> },
    Write,
}

/// Where a write was asked for, which is where its end is said.
pub(crate) enum AskedBy {
    Form(WeakEntity<Form>),
    Row(model_contract::Registered),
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

    fn begun(&mut self, login: Login) {
        self.sending = None;
        if let Asks::Add(adding) = &mut self.asks {
            adding.login = Some(login);
        }
    }

    /// The account it adds is new to the page.
    fn adds(&self) -> bool {
        matches!(&self.asks, Asks::Add(adding) if adding.again.is_none())
    }

    fn stopped(&mut self, problem: String) {
        self.sending = None;
        self.problem = Some(problem.into());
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
        self.nowhere = None;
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
            Then::Ask(step) => {
                let host = cx.host();
                let asked = async move { Ok::<_, Error>(stepped(host, *step).await) };
                let asked = cx.land(asked, |view, done, cx| {
                    view.stepped(done.map_err(said).flatten(), cx);
                });
                form.update(cx, |form, _| {
                    form.sending = Some(Sending::Step { _asked: asked });
                });
            }
        }
    }

    fn stepped(&mut self, done: Result<Stepped, String>, cx: &mut Context<Self>) {
        let Some(form) = self.form.clone() else {
            return;
        };
        match done {
            Ok(Stepped::Made(op)) => self.write(op, AskedBy::Form(form.downgrade()), cx),
            Ok(Stepped::Begun(login)) => form.update(cx, |form, cx| {
                form.begun(*login);
                cx.notify();
            }),
            Err(problem) => form.update(cx, |form, cx| {
                form.stopped(problem);
                cx.notify();
            }),
        }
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
            AskedBy::Form(form) => {
                self.problem = None;
                let _ = form.update(cx, |form, cx| {
                    form.problem = None;
                    form.sending = Some(Sending::Write);
                    cx.notify();
                });
            }
        }
        let removes = matches!(op, model_contract::Op::Remove { .. });
        let host = cx.host();
        cx.spawn(async move |this, cx| {
            let answer = host.ask::<Submit<model_contract::Contract>>(op).await;
            let ended = host.ended(model_contract::PROGRAM, answer).await;
            let gone_already = removes && refused_as_gone(&ended);
            let problem = match gone_already {
                true => None,
                false => design::ended(&ended),
            };
            let _ = this.update(cx, |view, cx| {
                view.written(asked_by, problem, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn written(&mut self, asked_by: AskedBy, problem: Option<String>, cx: &mut Context<Self>) {
        match asked_by {
            AskedBy::Row(account) => {
                let shown = cx.once_read_anew(move |view, cx| {
                    view.written_from_a_row(account, problem);
                    cx.notify();
                });
                shown.detach();
            }
            AskedBy::Form(form) => {
                self.written_from_a_form(form.upgrade(), problem, cx);
                self.read_held(cx);
            }
        }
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
            (Some(form), None) => {
                self.news = Some(News::Done(form.get().done()));
                if form.get().adds() {
                    self.sifted.show_all();
                }
                self.form = None;
            }
            (None, Some(problem)) => self.problem = Some(problem),
            (None, None) => {}
        }
    }

    fn with_adding<R>(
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
                let nodes = served.nodes();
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
