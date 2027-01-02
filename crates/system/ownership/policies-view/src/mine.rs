//! The reader's own policies and what their new items start on, and what the presses over them do.
use futures::try_join;
use ownership_contract::{
    Contract as Ownership, Op, PROGRAM, Party, Policy, PolicyId, Scope, ScopeDefault, ask,
};
use policy_view::Holdings;
use serde::{Deserialize, Serialize};
use view::WeakEntity;
use view::host::{Ended, Error};
use view::prelude::*;

use crate::edit::{Choice, OpenSheet, Problem, Sheet};
use crate::kinds::{Kinds, kinds};
use crate::{Page, Policies, words};

#[derive(PartialEq, Serialize, Deserialize)]
pub(crate) struct Mine {
    held: Holdings,
    /// The policy that lets anyone write, once ownership made it: the first item that needs it does.
    pub(crate) open: Option<PolicyId>,
    /// The policy that lets nobody else write, made the same way
    pub(crate) only_me: Option<PolicyId>,
    #[serde(with = "view::borsh_bytes")]
    pub(crate) defaults: Vec<ScopeDefault>,
    pub(crate) kinds: Kinds,
}

impl std::ops::Deref for Mine {
    type Target = Holdings;

    fn deref(&self) -> &Holdings {
        &self.held
    }
}

impl Mine {
    async fn read(host: Host, owner: Party) -> Result<Self, Error> {
        let held = policy_view::holdings(host.clone(), owner.clone());
        let open = host.query(ask::Open {
            owner: owner.clone(),
        });
        let only_me = host.query(ask::OnlyMe {
            owner: owner.clone(),
        });
        let defaults = host.query_all(|page| ask::Defaults {
            owner: owner.clone(),
            page,
        });
        let (held, open, only_me, defaults, kinds) =
            try_join!(held, open, only_me, defaults, kinds(&host))?;
        Ok(Self {
            held,
            open,
            only_me,
            defaults,
            kinds,
        })
    }

    /// Made by ownership itself, and never changed.
    pub(crate) fn is_built_in(&self, policy: &Policy) -> bool {
        [self.open, self.only_me].contains(&Some(policy.id))
    }

    /// What new items in `scope` start on by the owner's own choice there.
    pub(crate) fn default_of(&self, scope: &Scope) -> Option<PolicyId> {
        let mut defaults = self.defaults.iter();
        let chosen = defaults.find(|default| default.scope == *scope);
        chosen.map(|default| default.policy)
    }

    /// What they start on where nothing is chosen for `scope`: the choice for what it lies in, else only the owner.
    pub(crate) fn inherited(&self, scope: &Scope) -> Option<PolicyId> {
        let wider: Vec<Scope> = match scope {
            Scope::Kind(name) => {
                let kind = self.kinds.named(name);
                let of_its_program = kind.map(|kind| Scope::Program(kind.program.clone()));
                of_its_program.into_iter().chain([Scope::Global]).collect()
            }
            Scope::Program(_) => vec![Scope::Global],
            Scope::Global => Vec::new(),
        };
        let mut wider = wider.iter();
        let chosen = wider.find_map(|scope| self.default_of(scope));
        chosen.or(self.only_me)
    }
}

impl Policies {
    pub(crate) fn read_mine(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.reader() else {
            self.mine = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.mine,
            |_, reading| Mine::read(reading.host(), owner),
            Self::read_mine,
        );
        if let Some(sheet) = &self.sheet {
            sheet.update(cx, OpenSheet::read_items);
        }
    }

    /// The sheet while the page it was opened over is on top. One left with its write out waits there for the answer.
    pub(crate) fn shown_sheet(&self) -> Option<&Entity<OpenSheet>> {
        let is_on_top = *self.pages.top() == Page::Mine;
        self.sheet.as_ref().filter(|_| is_on_top)
    }

    fn sheet_is_saving(&self) -> bool {
        (self.sheet.as_ref()).is_some_and(|open| open.read(|open| open.form.busy()))
    }

    pub(crate) fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        if self.sheet_is_saving() {
            return;
        }
        let policy = match &sheet {
            Sheet::Edit(Some(id)) => (self.mine.ready()).and_then(|held| held.policy(*id)),
            _ => None,
        };
        let open = OpenSheet::new(sheet, policy.map(|policy| policy.name.as_str()));
        let open = cx.new(|_| open);
        open.update(cx, OpenSheet::read_items);
        self.sheet = Some(open);
        cx.notify();
    }

    /// A write under way holds its sheet, so its refusal has somewhere to be read.
    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        if !self.sheet_is_saving() {
            self.sheet = None;
            cx.notify();
        }
    }

    fn on_sheet(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut OpenSheet, &mut Context<OpenSheet>),
    ) {
        if let Some(open) = &self.sheet {
            open.update(cx, |open, cx| {
                change(open, cx);
                cx.notify();
            });
        }
    }

    pub(crate) fn pick_grant(&mut self, grant: Choice, cx: &mut Context<Self>) {
        self.on_sheet(cx, |open, _| open.picked = Some(grant));
    }

    pub(crate) fn add_person(&mut self, cx: &mut Context<Self>) {
        self.on_sheet(cx, OpenSheet::look_up);
    }

    pub(crate) fn remove_person(&mut self, party: &Party, cx: &mut Context<Self>) {
        self.on_sheet(cx, |open, _| open.remove(party));
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.sheet.clone() else {
            return;
        };
        let (editing, is_named) = open.read(|open| {
            let editing = match open.sheet {
                Sheet::Edit(editing) => editing,
                _ => None,
            };
            (editing, !open.form.text.text().trim().is_empty())
        });
        if !is_named {
            return self.on_sheet(cx, |open, _| open.form.stops(Problem::Empty));
        }
        let mine = self.mine.ready();
        let policy = editing.and_then(|id| mine.and_then(|held| held.policy(id)));
        let is_gone = editing.is_some() & policy.is_none();
        if is_gone {
            return;
        }
        match open.read(|open| open.saves(policy)) {
            Some(op) => self.send(op, cx),
            None => self.close_sheet(cx),
        }
    }

    pub(crate) fn retire(&mut self, policy: u64, cx: &mut Context<Self>) {
        self.send(Op::Retire { policy }, cx);
    }

    pub(crate) fn switch(&mut self, from: u64, to: u64, cx: &mut Context<Self>) {
        self.send(Op::Switch { from, to }, cx);
    }

    pub(crate) fn set_default(
        &mut self,
        scope: Scope,
        policy: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let unchanged = self
            .mine
            .ready()
            .is_some_and(|mine| mine.default_of(&scope) == policy);
        if unchanged {
            self.close_sheet(cx);
            return;
        }
        self.send(Op::SetDefault { scope, policy }, cx);
    }

    fn send(&mut self, op: Op, cx: &mut Context<Self>) {
        let Some(open) = self.sheet.clone().filter(|_| !self.sheet_is_saving()) else {
            return;
        };
        let landed = words::changed(&op);
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<Ownership>>(op).await;
            host.ended(PROGRAM, answer).await
        };
        let sheet = open.downgrade();
        let sending = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.sent(&sheet, landed, &ended, cx);
        });
        open.update(cx, |open, cx| {
            open.form.sends(sending);
            cx.notify();
        });
    }

    fn sent(
        &mut self,
        sheet: &WeakEntity<OpenSheet>,
        landed: &'static str,
        ended: &Ended,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = sheet
            .upgrade()
            .filter(|open| self.sheet.as_ref() == Some(open))
        else {
            return;
        };
        let Some(said) = design::ended(ended) else {
            self.sheet = None;
            self.results.say(landed);
            return cx.notify();
        };
        open.update(cx, |open, cx| {
            open.form.sending = None;
            open.form.stops(Problem::Refused(said));
            cx.notify();
        });
    }
}
