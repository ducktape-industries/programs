//! The secret that is open: its row, how its value stands to everyone who may read it, the box a new
//! value is typed in, and the value itself while it is shown. Opening another drops it whole.
use secrets_contract::{CopyState, SecretRow, ask};
use secrets_sealed::{Entering, Shut, Stands};
use view::prelude::*;

use crate::words;

pub(crate) const PUT_NEW: &str = "secret-put-new";
pub(crate) const LET_IN: &str = "secret-let-in";
pub(crate) const COPY: &str = "copy";

#[derive(Default)]
pub(crate) struct Put {
    pub(crate) typed: TextField,
    pub(crate) is_open: bool,
}

/// An agent picked to open a secret, and whom that lets in beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AgentPicked {
    pub(crate) account: u64,
    pub(crate) manager: u64,
    /// The computers its keys are on, as far as they were named.
    pub(crate) on: Vec<String>,
}

/// A value as this device opened it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Value {
    pub(crate) number: u64,
    pub(crate) text: String,
}

/// What stands between this device and the value of a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Here {
    /// This device is still read into its account.
    Reading,
    NoValue,
    /// An earlier version kept it on a computer, and it is moved to its readers' devices.
    OnItsWay,
    /// This account has no copy yet.
    NoCopy,
    /// Another device of this account has what opens the copy.
    Elsewhere,
    /// An app on the same key as this device has its place in the account.
    Taken,
    /// The app is older than what secrets are opened with.
    OldApp,
    Refused(String),
    Opens,
}

pub(crate) struct OpenSecret {
    account: u64,
    pub(crate) owner: u64,
    pub(crate) name: String,
    pub(crate) row: Reread<Option<SecretRow>>,
    pub(crate) stands: Reread<Option<Stands>>,
    pub(crate) taking_off: Option<u64>,
    pub(crate) picked: Option<AgentPicked>,
    pub(crate) is_deleting: bool,
    pub(crate) put: Entity<Put>,
    pub(crate) shown: Option<Value>,
    pub(crate) unopened: Option<String>,
    is_elsewhere: bool,
    pub(crate) did: Option<(u64, &'static str)>,
    pub(crate) answers: design::Answers,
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

impl OpenSecret {
    pub(crate) fn open(account: u64, owner: u64, name: String, cx: &mut Context<Self>) -> Self {
        let mut open = Self {
            account,
            owner,
            name,
            row: Reread::default(),
            stands: Reread::default(),
            taking_off: None,
            picked: None,
            is_deleting: false,
            put: cx.new(|_| Put::default()),
            shown: None,
            unopened: None,
            is_elsewhere: false,
            did: None,
            answers: design::Answers::default(),
        };
        open.read_row(cx);
        open.read_stands(cx);
        open
    }

    pub(crate) fn is_mine(&self) -> bool {
        self.account == self.owner
    }

    pub(crate) fn of(&self) -> secrets_contract::SecretRef {
        secrets_contract::SecretRef {
            owner: self.owner,
            name: self.name.clone(),
        }
    }

    pub(crate) fn read_row(&mut self, cx: &mut Context<Self>) {
        self.row = Reread::default();
        let (owner, name) = (self.owner, self.name.clone());
        let asked = ask::Ref { owner, name };
        cx.stand(self, |open| &mut open.row, asked, |row| row, |_, _| {});
    }

    pub(crate) fn read_stands(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |open| &mut open.stands,
            |open, reading| {
                let (host, of) = (reading.host(), open.of());
                async move { secrets_sealed::stands(&host, &of).await }
            },
            Self::read_stands,
            |open, _| open.moved(),
        );
    }

    /// What was shown or refused of a value is of that value, and to whoever may still read it.
    fn moved(&mut self) {
        self.is_elsewhere = false;
        self.unopened = None;
        let number = self.standing().and_then(|stands| stands.value.as_ref());
        let number = number.map(|value| value.number);
        let may_read = self.is_let_in(self.account);
        let holds = |shown: &Value| may_read & (Some(shown.number) == number);
        self.shown = self.shown.take().filter(holds);
    }

    fn standing(&self) -> Option<&Stands> {
        self.stands.ready()?.as_ref()
    }

    /// Whether an account may read the secret: its owner, and whom the owner let in.
    pub(crate) fn is_let_in(&self, account: u64) -> bool {
        let is_reader = |stands: &Stands| stands.let_in().any(|reader| reader == account);
        self.standing()
            .is_some_and(|stands| (account == self.owner) | is_reader(stands))
    }

    /// Whether this account may open it, as soon as that is read.
    pub(crate) fn may_read(&self) -> Option<bool> {
        self.standing().map(|_| self.is_let_in(self.account))
    }

    fn copy(&self) -> Option<CopyState> {
        let stands = self.standing()?;
        let mut everyone = std::iter::once(&stands.owner).chain(&stands.readers);
        let me = everyone.find(|reader| reader.account == self.account);
        me.map(|reader| reader.state)
    }

    /// What stands between this device, `entering` its account, and the value; none until that is read.
    pub(crate) fn here(&self, entering: &Entering) -> Option<Here> {
        let stands = self.standing()?;
        let is_moved = stands.plain_on.is_some();
        if stands.value.is_none() {
            return Some(match is_moved {
                true => Here::OnItsWay,
                false => Here::NoValue,
            });
        }
        Some(match entering {
            Entering::Unread => Here::Reading,
            Entering::Unsupported => Here::OldApp,
            Entering::Refused(why) => Here::Refused(why.clone()),
            Entering::Waiting => Here::Elsewhere,
            Entering::Taken => Here::Taken,
            Entering::Within if self.is_elsewhere => Here::Elsewhere,
            Entering::Within => match self.copy() {
                Some(CopyState::Opens | CopyState::UnderEarlierKey) => Here::Opens,
                _ if is_moved => Here::OnItsWay,
                _ => Here::NoCopy,
            },
        })
    }

    /// This device's pass into its account ended anew, so what it could not open it may now.
    pub(crate) fn entered(&mut self, cx: &mut Context<Self>) {
        self.is_elsewhere = false;
        self.unopened = None;
        cx.notify();
    }

    pub(crate) fn asks_to_take_off(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        self.taking_off = reader;
        cx.notify();
    }

    pub(crate) fn asks_to_let_in(&mut self, agent: Option<AgentPicked>, cx: &mut Context<Self>) {
        self.picked = agent;
        cx.notify();
    }

    pub(crate) fn asks_to_delete(&mut self, asks: bool, cx: &mut Context<Self>) {
        self.is_deleting = asks;
        cx.notify();
    }

    pub(crate) fn draws(&self, button: &str) -> bool {
        let is_drawn = self.row.ready().is_some_and(Option::is_some) & self.standing().is_some();
        let is_shut = match button {
            PUT_NEW => !self.put.get().is_open,
            _ => self.taking_off.is_none() & self.picked.is_none(),
        };
        is_drawn & is_shut & self.is_mine()
    }

    pub(crate) fn opened(
        &mut self,
        opened: Result<Value, Shut>,
        copy: bool,
        from: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        match opened {
            Ok(value) if copy => {
                design::copies(value.text, COPY, |open: &mut Self| &mut open.answers, cx);
            }
            Ok(value) => {
                let times = self.did.map_or(1, |(times, _)| times + 1);
                self.shown = Some(value);
                self.did = Some((times, say!(value_shown)));
            }
            Err(Shut::OnAnotherDevice) => self.is_elsewhere = true,
            Err(why) => self.unopened = Some(words::shut(&why, &self.name, from)),
        }
        cx.notify();
    }

    pub(crate) fn hide(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        cx.notify();
    }
}
