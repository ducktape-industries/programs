//! What is open: one secret, with its row and the value this device opened, and for its owner where
//! its value stands, the box a new value is typed in and who may open it; or one ask, with a box of
//! its own. Opening another drops it whole.
use secrets_contract::{SecretRow, ValueStanding, ask};
use view::prelude::*;

use crate::{act, read, words};

pub(crate) const PUT_NEW: &str = "secret-put-new";
pub(crate) const LET_IN: &str = "secret-let-in";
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

/// Whom a secret's owner let open it: an account, or whoever a read policy admits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Opener {
    Account(u64),
    Policy(u64),
}

pub(crate) struct OpenSecret {
    account: u64,
    pub(crate) owner: u64,
    pub(crate) name: String,
    pub(crate) row: Reread<Option<SecretRow>>,
    pub(crate) value: Reread<ValueStanding>,
    pub(crate) readers: Reread<Vec<u64>>,
    pub(crate) policy: Reread<Option<String>>,
    pub(crate) may: Reread<bool>,
    pub(crate) taking_off: Option<Opener>,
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
            Kept::Taking => say!(waiting_for_vault_to_take),
            Kept::Held => say!(kept_by_vault),
            Kept::Nowhere => say!(no_value_in_vault),
        }
    }

    pub(crate) fn puts(self) -> &'static str {
        match self {
            Kept::Taking | Kept::Held => words::PUT_NEW.said(),
            Kept::Nowhere => say!(put_a_value),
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
    pub(crate) fn open(account: u64, owner: u64, name: String, cx: &mut Context<Self>) -> Self {
        let mut open = Self {
            account,
            owner,
            name,
            row: Reread::default(),
            value: Reread::default(),
            readers: Reread::default(),
            policy: Reread::default(),
            may: Reread::default(),
            taking_off: None,
            put: cx.new(|_| Put::default()),
            shown: None,
            unopened: None,
            did: None,
            answers: design::Answers::default(),
        };
        open.read_row(cx);
        match open.is_mine() {
            true => {
                open.read_value(cx);
                open.read_readers(cx);
            }
            false => open.read_may(cx),
        }
        open
    }

    pub(crate) fn is_mine(&self) -> bool {
        self.account == self.owner
    }

    pub(crate) fn read_row(&mut self, cx: &mut Context<Self>) {
        self.row = Reread::default();
        let (owner, name) = (self.owner, self.name.clone());
        let asked = ask::Ref { owner, name };
        cx.stand(
            self,
            |open| &mut open.row,
            asked,
            |row| row,
            Self::read_policy,
        );
    }

    fn read_policy(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.read_policy_named().filter(|_| self.is_mine()) else {
            return;
        };
        let asked = ownership_contract::ask::Policy { id };
        let named = |policy: Option<ownership_contract::Policy>| policy.map(|policy| policy.name);
        cx.stand(self, |open| &mut open.policy, asked, named, |_, _| {});
    }

    pub(crate) fn read_policy_named(&self) -> Option<u64> {
        self.row.ready()?.as_ref()?.access.read
    }

    pub(crate) fn read_may(&mut self, cx: &mut Context<Self>) {
        self.may = Reread::default();
        let asked = ask::MayRead {
            owner: self.owner,
            name: self.name.clone(),
            account: self.account,
        };
        cx.stand(self, |open| &mut open.may, asked, |may| may, |_, _| {});
    }

    pub(crate) fn read_readers(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |open| &mut open.readers,
            |open, reading| read::readers(reading.host(), open.owner, open.name.clone()),
            Self::read_readers,
        );
    }

    /// Who may open the secret beside its owner, once both the accounts and the row are read.
    pub(crate) fn who_opens(&self) -> Option<Vec<Opener>> {
        let accounts = self.readers.ready()?.iter().copied().map(Opener::Account);
        self.row.ready()?;
        let policy = self.read_policy_named().map(Opener::Policy);
        Some(accounts.chain(policy).collect())
    }

    pub(crate) fn picked(&self, account: u64) -> bool {
        let is_let_in = |readers: &Vec<u64>| readers.contains(&account);
        self.readers.ready().is_some_and(is_let_in)
    }

    pub(crate) fn asks_to_take_off(&mut self, reader: Option<Opener>, cx: &mut Context<Self>) {
        self.taking_off = reader;
        cx.notify();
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

    pub(crate) fn is_value_awaited(&self) -> bool {
        let is_read = self.value.ready().is_some() | self.value.failed().is_some();
        self.is_mine() & !is_read
    }

    pub(crate) fn draws(&self, button: &str) -> bool {
        let is_drawn = self.row.ready().is_some_and(Option::is_some) & !self.is_value_awaited();
        let is_shut = match button {
            PUT_NEW => !self.put.get().is_open,
            _ => self.taking_off.is_none(),
        };
        is_drawn & is_shut & self.is_mine()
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
                    open.did = Some((times, say!(value_is_shown)));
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
