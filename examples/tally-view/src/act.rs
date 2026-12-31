//! What a person does here: add a thing, count, change one and remove one, one at a time, and what the
//! view says where it did not go through.
use serde::{Deserialize, Serialize};
use tally_contract::{Contract, NAME_AT_MOST, NOTE_AT_MOST, Op, Thing};
use view::prelude::*;

use crate::{Route, Tally};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Form {
    /// The thing it changes. One to add has no id yet.
    pub(crate) of: Option<u64>,
    pub(crate) name: TextField,
    pub(crate) note: TextField,
}

impl Form {
    fn op(&self) -> Op {
        let (name, note) = (self.name.text(), self.note.text());
        match self.of {
            Some(id) => Op::Change { id, name, note },
            None => Op::Add { name, note },
        }
    }

    pub(crate) fn is_whole(&self) -> bool {
        let fits = !is_over(&self.name, NAME_AT_MOST) & !is_over(&self.note, NOTE_AT_MOST);
        !self.name.is_blank() & fits
    }
}

pub(crate) fn is_over(field: &TextField, most: usize) -> bool {
    field.text().trim().chars().count() > most
}

impl Tally {
    /// Beside the list this stays in reach while its form is open, and what is typed there stays too.
    pub(crate) fn begin_to_add(&mut self, cx: &mut Context<Self>) {
        if !self.form.as_ref().is_some_and(|form| form.of.is_none()) {
            self.show_form(Form::default(), cx);
        }
    }

    pub(crate) fn begin_to_change(&mut self, thing: &Thing, cx: &mut Context<Self>) {
        let form = Form {
            of: Some(thing.id),
            name: TextField::new(&thing.name),
            note: TextField::new(&thing.note),
        };
        self.show_form(form, cx);
    }

    fn show_form(&mut self, form: Form, cx: &mut Context<Self>) {
        self.form = Some(form);
        self.refused = None;
        cx.notify();
    }

    pub(crate) fn close_form(&mut self, cx: &mut Context<Self>) {
        self.form = None;
        self.refused = None;
        cx.notify();
    }

    pub(crate) fn send_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.is_whole()) else {
            return;
        };
        let (op, name) = (form.op(), form.name.text());
        self.act(op, move |why| say!(not_kept, name, why), cx);
    }

    pub(crate) fn count(&mut self, thing: &Thing, cx: &mut Context<Self>) {
        let (id, name) = (thing.id, thing.name.clone());
        let failed = move |why: &str| say!(not_counted, name, why);
        self.act(Op::Count { id, by: 1 }, failed, cx);
    }

    pub(crate) fn asks_to_remove(&mut self, id: Option<u64>, cx: &mut Context<Self>) {
        self.removing = id;
        cx.notify();
    }

    pub(crate) fn remove(&mut self, thing: &Thing, cx: &mut Context<Self>) {
        let (id, name) = (thing.id, thing.name.clone());
        let failed = move |why: &str| say!(not_removed, name, why);
        self.act(Op::Remove { id }, failed, cx);
    }

    /// Sends one op, and none while one is under way. `failed` names what did not happen, since its
    /// person may be on another page by then.
    fn act(
        &mut self,
        op: Op,
        failed: impl FnOnce(&str) -> String + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let sent = cx.host().ask::<Submit<Contract>>(op.clone());
        self.out = Some(cx.land(sent, move |view, answer, cx| {
            if let Ok(Submitted::Applied { output, .. }) = &answer {
                view.went_through(&op, output, cx);
                view.out = Some(cx.once_read_anew(Self::lets_go));
                return;
            }
            view.refused = design::failure_as(&answer, |why| failed(design::clause(why)));
            view.lets_go(cx);
        }));
        cx.notify();
    }

    /// Leaves what is done with, where its person is still on it.
    fn went_through(&mut self, op: &Op, output: &[u8], cx: &mut Context<Self>) {
        let form = self.form.as_ref().map(|form| form.of);
        match op {
            Op::Add { .. } if form == Some(None) => {
                let added = view::methods::decode(output).ok();
                self.go(added.map(Route::Thing).unwrap_or_default(), cx);
            }
            Op::Change { id, .. } if form == Some(Some(*id)) => self.close_form(cx),
            Op::Remove { id } if self.route.thing() == Some(*id) => self.go(Route::List, cx),
            _ => {}
        }
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.out = None;
        self.removing = None;
        cx.notify();
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some()
    }
}
