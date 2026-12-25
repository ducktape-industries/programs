//! What is open: one secret, with its row, where its value stands, the box a new value is typed in and
//! the value this device opened; or one ask, with a box of its own. Opening another drops it whole.
use secrets_contract::{SecretRow, ValueStanding, ask};
use view::methods::ClipboardWrite;
use view::prelude::*;

use crate::{act, words};

pub(crate) const PUT_NEW: &str = "secret-put-new";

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
    pub(crate) name: String,
    pub(crate) row: Reread<Option<SecretRow>>,
    pub(crate) value: Reread<ValueStanding>,
    pub(crate) put: Entity<Put>,
    pub(crate) shown: Option<(u64, String)>,
    pub(crate) unopened: Option<String>,
    pub(crate) did: Option<(u64, &'static str)>,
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
            name: name.clone(),
            row: Reread::default(),
            value: Reread::default(),
            put: cx.new(|_| Put::default()),
            shown: None,
            unopened: None,
            did: None,
        };
        let asked = ask::Ref {
            owner,
            name: name.clone(),
        };
        cx.stand(&mut open, |open| &mut open.row, asked, |row| row, |_, _| {});
        cx.stand(
            &mut open,
            |open| &mut open.value,
            ask::Value { owner, name },
            |standing| standing,
            |_, _| {},
        );
        open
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
            let times = open.did.map_or(1, |(times, _)| times + 1);
            match opened {
                Ok(value) if copy => {
                    cx.host().notify::<ClipboardWrite>(value);
                    open.did = Some((times, words::COPIED));
                }
                Ok(value) => {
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
