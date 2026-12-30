//! What the account may do about others and itself: whom it blocks, the way to what was reported where
//! it runs the network, and ending the account with the agents it manages.
use identity_role::{AccountNumber, Known, Standing, Which, act, ask};
use ownership_role::{WhichGroup, WhichMembers};
use std::collections::BTreeMap;
use store::PageRequest;
use trust_view::{Landed, Trust};
use view::prelude::*;
use view::{Paged, Task};

use crate::Settings;
use crate::queries::{Account, Agent, Seat};

const BLOCKED: u64 = 20;

#[derive(Default)]
pub(crate) struct Governed {
    pub(crate) trust: Option<Entity<Trust>>,
    /// Whom an act about landed, until the page has read what it did.
    landed: BTreeMap<AccountNumber, Task<()>>,
    /// How many others own the network beside the reader, none where they don't.
    beside: Reread<Option<usize>>,
    blocked: Option<Paged<Known, Settings>>,
    pub(crate) deleting: Option<Deleting>,
}

#[derive(Default)]
pub(crate) struct Deleting {
    pub(crate) typed: TextField,
    sending: Option<Task<()>>,
    pub(crate) problem: Option<String>,
}

impl Deleting {
    pub(crate) fn busy(&self) -> bool {
        self.sending.is_some()
    }
}

impl Account {
    fn is_a_person(&self) -> bool {
        self.kind == identity_role::Kind::User
    }

    pub(crate) fn ends_with_it(&self) -> Vec<AccountNumber> {
        let agents = self.standing_agents().map(|agent| agent.number);
        agents.chain(self.computers.iter().copied()).collect()
    }

    pub(crate) fn standing_agents(&self) -> impl Iterator<Item = &Agent> {
        (self.agents.iter()).filter(|agent| agent.standing() != Standing::Revoked)
    }
}

/// How many own the network beside `me`, none where `me` doesn't.
async fn owners_beside(host: Host, me: AccountNumber) -> Result<Option<usize>, Error> {
    let mut owners = Vec::new();
    let mut after = None;
    loop {
        let listed = host.query(ownership_role::ask::GroupWith {
            of: WhichGroup::Owners,
            members: WhichMembers::All(PageRequest { after, limit: None }),
        });
        let Some(listed) = listed.await?.and_then(|listed| listed.read()) else {
            return Ok(None);
        };
        owners.extend(listed.members.items);
        after = listed.members.next;
        if after.is_none() {
            break;
        }
    }
    Ok(owners.contains(&me).then(|| owners.len() - 1))
}

impl Settings {
    pub(crate) fn person(&self) -> Option<&Account> {
        match self.account.ready()? {
            Some(Seat::Account(account)) => Some(account).filter(|account| account.is_a_person()),
            _ => None,
        }
    }

    pub(crate) fn blocked(&self) -> Option<&Paged<Known, Settings>> {
        self.governed.blocked.as_ref()
    }

    /// How many others run the network beside the reader: nothing to whoever does not run it.
    pub(crate) fn runs_beside(&self) -> Option<usize> {
        *self.governed.beside.ready()?
    }

    pub(crate) fn read_governed(&mut self, cx: &mut Context<Self>) {
        self.governed = Governed {
            trust: self.governed.trust.take(),
            deleting: self.governed.deleting.take(),
            ..Governed::default()
        };
        let Some(by) = self.session.account else {
            return;
        };
        (self.governed.trust).get_or_insert_with(|| {
            let trust = cx.new(|_| Trust::default());
            cx.subscribe(&trust, Self::shows_what_landed).detach();
            trust
        });
        self.governed.blocked = Some(Paged::new(
            move |reading, after| {
                let page = PageRequest {
                    after,
                    limit: Some(BLOCKED),
                };
                let host = reading.host();
                async move {
                    let which = Which::BlockedBy(by);
                    let blocked = host.query(ask::Find { which, page }).await?.accounts;
                    let accounts = blocked.items.iter().filter_map(|blocked| blocked.read());
                    Ok((accounts.collect(), blocked.next))
                }
            },
            |view: &mut Settings| view.governed.blocked.as_mut(),
            cx,
        ));
        self.read_owners(cx);
    }

    fn read_owners(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.governed.beside,
            move |_, reading| owners_beside(reading.host(), me),
            Self::read_owners,
        );
    }

    /// The screen of what was reported, where a program keeps what is said.
    pub(crate) fn reports_link(&self) -> Option<String> {
        let keeper = self.keeps_talk.program()?;
        ducklink::mint(
            &self.session.chain_id,
            keeper,
            &[messaging_trait::link::REPORTS],
        )
    }

    fn shows_what_landed(
        &mut self,
        _: Entity<Trust>,
        &Landed { account }: &Landed,
        cx: &mut Context<Self>,
    ) {
        let shown = cx.once_read_anew(move |view, cx| {
            view.governed.landed.remove(&account);
            cx.notify();
        });
        self.governed.landed.insert(account, shown);
    }

    pub(crate) fn is_unblocking(&self, account: AccountNumber) -> bool {
        let trust = self.governed.trust.as_ref();
        let is_sent = trust.is_some_and(|trust| trust.get().is_busy(account));
        is_sent | self.governed.landed.contains_key(&account)
    }

    pub(crate) fn unblock(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        if let Some(trust) = &self.governed.trust {
            trust.update(cx, |trust, cx| trust.unblock(account, cx));
        }
    }

    pub(crate) fn more_blocked(&mut self, cx: &mut Context<Self>) {
        if let Some(blocked) = &mut self.governed.blocked {
            blocked.more(cx);
        }
    }

    pub(crate) fn begin_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.governed.deleting = Some(Deleting::default());
        window.focus("settings/delete/name");
        cx.notify();
    }

    pub(crate) fn keep_account(&mut self, cx: &mut Context<Self>) {
        let busy = (self.governed.deleting.as_ref()).is_some_and(Deleting::busy);
        if !busy {
            self.governed.deleting = None;
            cx.notify();
        }
    }

    pub(crate) fn may_delete(&self) -> bool {
        let asked = self.governed.deleting.as_ref().zip(self.person());
        asked.is_some_and(|(deleting, account)| deleting.typed.text().trim() == account.name)
    }

    pub(crate) fn delete_account(&mut self, cx: &mut Context<Self>) {
        let confirmed = self.may_delete();
        let account = self.person().filter(|_| confirmed);
        let Some(accounts) = account.map(|account| {
            let mut accounts = account.ends_with_it();
            accounts.push(account.number);
            accounts
        }) else {
            return;
        };
        let Some(deleting) = self.governed.deleting.as_mut().filter(|held| !held.busy()) else {
            return;
        };
        let sent = cx.host().act(act::RevokeMany { accounts });
        deleting.problem = None;
        deleting.sending = Some(cx.hear(sent, |view, ended, cx| {
            match (&mut view.governed.deleting, design::ended(&ended)) {
                (Some(deleting), Some(problem)) => {
                    deleting.sending = None;
                    deleting.problem = Some(problem);
                }
                (deleting, None) => {
                    *deleting = None;
                    view.results.say(say!(account_deleted));
                }
                (None, Some(_)) => {}
            }
            cx.notify();
        }));
        cx.notify();
    }
}
