//! What is open: one secret, with its row, where its value stands, the box a new value is typed in and
//! the value this device opened; or one ask, with a box of its own. Opening another drops it whole.
use secrets_contract::{SecretRow, ValueStanding, ask};
use view::prelude::*;

use crate::{act, words};

pub(crate) const PUT_NEW: &str = "secret-put-new";
pub(crate) const COPY: &str = "copy";

#[derive(Default)]
pub(crate) enum Open {
    #[default]
    Nothing,
    Secret(Entity<OpenSecret>),
    Ask(Entity<OpenAsk>),
}

#[derive(Default)]
pub(crate) struct Put {
    pub(crate) typed: TextField,
    pub(crate) is_open: bool,
}

pub(crate) struct OpenAsk {
    pub(crate) id: u64,
    pub(crate) put: Entity<Put>,
}

pub(crate) struct OpenSecret {
    owner: u64,
    pub(crate) name: String,
    pub(crate) row: Reread<Option<SecretRow>>,
    pub(crate) value: Reread<ValueStanding>,
    pub(crate) put: Entity<Put>,
    pub(crate) shown: Option<(u64, String)>,
    pub(crate) unopened: Option<String>,
    pub(crate) did: Option<(u64, &'static str)>,
    pub(crate) answers: design::Answers,
}

/// Where a secret's value stands with the vault.
#[derive(Clone, Copy)]
pub(crate) enum Kept {
    Taking,
    Held,
    Nowhere,
}

impl Kept {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Kept::Taking => words::TAKING,
            Kept::Held => words::KEPT,
            Kept::Nowhere => words::NO_VALUE,
        }
    }
}

impl Put {
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        self.is_open = true;
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.is_open = false;
        self.typed.reset("");
        cx.notify();
    }
}

impl OpenAsk {
    pub(crate) fn open(id: u64, cx: &mut Context<Self>) -> Self {
        let put = cx.new(|_| Put::default());
        Self { id, put }
    }
}

impl OpenSecret {
    pub(crate) fn open(owner: u64, name: String, cx: &mut Context<Self>) -> Self {
        let mut open = Self {
            owner,
            name,
            row: Reread::default(),
            value: Reread::default(),
            put: cx.new(|_| Put::default()),
            shown: None,
            unopened: None,
            did: None,
            answers: design::Answers::default(),
        };
        open.read_row(cx);
        open.read_value(cx);
        open
    }

    pub(crate) fn read_row(&mut self, cx: &mut Context<Self>) {
        self.row = Reread::default();
        let (owner, name) = (self.owner, self.name.clone());
        let asked = ask::Ref { owner, name };
        cx.stand(self, |open| &mut open.row, asked, |row| row, |_, _| {});
    }

    pub(crate) fn read_value(&mut self, cx: &mut Context<Self>) {
        self.value = Reread::default();
        let (owner, name) = (self.owner, self.name.clone());
        let asked = ask::Value { owner, name };
        cx.stand(self, |open| &mut open.value, asked, |held| held, |_, _| {});
    }

    pub(crate) fn kept(&self) -> Option<Kept> {
        let value = self.value.ready()?;
        Some(match (value.waiting.is_some(), value.held.is_some()) {
            (true, _) => Kept::Taking,
            (false, true) => Kept::Held,
            (false, false) => Kept::Nowhere,
        })
    }

    pub(crate) fn offers_a_new_value(&self) -> bool {
        let is_drawn = self.row.ready().is_some_and(Option::is_some);
        is_drawn & !self.put.get().is_open
    }

    pub(crate) fn show(&mut self, id: u64, sealed: Vec<u8>, copy: bool, cx: &mut Context<Self>) {
        let opening = act::open(cx.host(), sealed);
        cx.hear(opening, move |open, opened, cx| {
            open.unopened = None;
            match opened {
                Ok(value) if copy => {
                    design::copies(value, COPY, |open: &mut Self| &mut open.answers, cx);
                }
                Ok(value) => {
                    let times = open.did.map_or(1, |(times, _)| times + 1);
                    open.shown = Some((id, value));
                    open.did = Some((times, words::SHOWN));
                }
                Err(said) => open.unopened = Some(said),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn hide(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        cx.notify();
    }
}
