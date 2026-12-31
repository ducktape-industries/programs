//! What a person does here: follow a feed, change one, look at it again, say that it reads right and stop
//! following it, one at a time, and what became of it where it did not go through.
use feeds_contract::{Contract, Feed, Op};
use serde::{Deserialize, Serialize};
use view::TextField;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::{Feeds, Route, words};

/// The minutes between two looks that are offered: what a feed stays in blocks for makes a longer wait
/// the first choice of one that is new.
pub(crate) const EVERY: [u32; 4] = [10, 60, 240, 1_440];
const AT_FIRST: u32 = 240;

/// What is typed of a feed, to follow it or to change the one named by `of`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Form {
    pub(crate) of: Option<String>,
    pub(crate) url: TextField,
    pub(crate) name: TextField,
    pub(crate) every: u32,
}

impl Form {
    fn op(&self) -> Op {
        let (url, every) = (self.url.text().trim().to_owned(), self.every);
        match self.of.clone() {
            Some(name) => Op::Change {
                name,
                url: Some(url),
                every: Some(every),
                how: None,
            },
            None => Op::Follow {
                name: self.name.text().trim().to_owned(),
                url,
                every,
                how: None,
            },
        }
    }

    pub(crate) fn is_whole(&self) -> bool {
        let is_said = |field: &TextField| !field.text().trim().is_empty();
        is_said(&self.url) && (self.of.is_some() || is_said(&self.name))
    }
}

impl Feeds {
    pub(crate) fn begin_to_follow(&mut self, cx: &mut Context<Self>) {
        let every = AT_FIRST;
        self.show_form(
            Form {
                every,
                ..Form::default()
            },
            cx,
        );
    }

    pub(crate) fn begin_to_change(&mut self, feed: &Feed, cx: &mut Context<Self>) {
        let form = Form {
            of: Some(feed.name.clone()),
            url: TextField::new(&feed.url),
            name: TextField::default(),
            every: feed.every,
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

    pub(crate) fn looks_every(&mut self, every: u32, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.form {
            form.every = every;
        }
        cx.notify();
    }

    pub(crate) fn send_form(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.is_whole()) else {
            return;
        };
        self.act(form.op(), cx);
    }

    pub(crate) fn look_again(&mut self, name: String, cx: &mut Context<Self>) {
        let again = Op::Change {
            name,
            url: None,
            every: None,
            how: None,
        };
        self.act(again, cx);
    }

    pub(crate) fn look_at_a_thing_again(&mut self, address: String, cx: &mut Context<Self>) {
        self.act(Op::LookAgain { address }, cx);
    }

    pub(crate) fn reads_right(&mut self, name: String, cx: &mut Context<Self>) {
        self.act(Op::Confirm { name }, cx);
    }

    pub(crate) fn asks_to_stop(&mut self, is_stopping: bool, cx: &mut Context<Self>) {
        self.open.is_stopping = is_stopping;
        cx.notify();
    }

    pub(crate) fn stop(&mut self, name: String, cx: &mut Context<Self>) {
        self.act(Op::Unfollow { name }, cx);
    }

    fn act(&mut self, op: Op, cx: &mut Context<Self>) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        let sent = cx.host().ask::<Submit<Contract>>(op.clone());
        self.out = Some(cx.hear(sent, move |view, answer, cx| match answer {
            Ok(Submitted::Applied { .. }) => view.went_through(&op, cx),
            answer => {
                let why = design::failure(&answer).unwrap_or_default();
                view.did_not_go_through(&op, &why, cx);
            }
        }));
        cx.notify();
    }

    fn went_through(&mut self, op: &Op, cx: &mut Context<Self>) {
        let is_still_there = self.is_where_it_was_asked(op);
        match op {
            Op::Follow { name, .. } if is_still_there => self.go(Route::Feed(name.clone()), cx),
            Op::Change { .. } if is_still_there => self.close_form(cx),
            Op::Unfollow { .. } if is_still_there => self.go(Route::List, cx),
            _ => {}
        }
        self.out = Some(cx.once_read_anew(Self::lets_go));
    }

    fn did_not_go_through(&mut self, op: &Op, why: &str, cx: &mut Context<Self>) {
        self.refused = Some(match (self.is_where_it_was_asked(op), named(op)) {
            (false, Some(name)) => words::refused_of(name, why),
            _ => why.to_owned(),
        });
        self.lets_go(cx);
    }

    /// Whether what was pressed is still in front of whoever pressed it.
    fn is_where_it_was_asked(&self, op: &Op) -> bool {
        match (op, &self.form) {
            (Op::Follow { .. }, form) => form.as_ref().is_some_and(|form| form.of.is_none()),
            (Op::LookAgain { address }, _) => {
                let thing = self.open.thing.ready().and_then(Option::as_ref);
                thing.is_some_and(|thing| thing.opens == *address)
            }
            (_, Some(form)) => form.of.as_deref() == named(op),
            (_, None) => self.route.name() == named(op),
        }
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.out = None;
        self.open.is_stopping = false;
        cx.notify();
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.out.is_some()
    }
}

/// The feed something was asked of, or the address of a thing.
fn named(op: &Op) -> Option<&str> {
    match op {
        Op::Follow { name, .. }
        | Op::Change { name, .. }
        | Op::Unfollow { name }
        | Op::Confirm { name } => Some(name),
        Op::LookAgain { address } => Some(address),
        _ => None,
    }
}
