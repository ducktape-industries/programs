//! What is open: one secret, with its row, where its value stands, the box a new value is typed in and
//! the value this device opened; or one ask, with a box of its own. Opening another drops it whole.
use secrets_contract::{SecretRow, ValueStanding, ask};
use view::methods::ClipboardWrite;
use view::prelude::*;

use crate::act;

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

    pub(crate) fn show(&mut self, id: u64, sealed: Vec<u8>, copy: bool, cx: &mut Context<Self>) {
        let opening = act::open(cx.host(), sealed);
        cx.hear(opening, move |open, opened, cx| {
            open.unopened = None;
            match opened {
                Ok(value) if copy => cx.host().notify::<ClipboardWrite>(value),
                Ok(value) => open.shown = Some((id, value)),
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
