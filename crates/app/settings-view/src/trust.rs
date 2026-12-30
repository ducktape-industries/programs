//! What the account may do about others and itself: whom it blocks, what was reported where it
//! runs the network, and ending the account with the agents it manages.
use identity_contract::{AccountNumber, Card, Op, PageRequest, Standing, ask};
use messaging_trait::ask::Reported;
use std::collections::BTreeMap;
use trust_view::{Landed, Trust};
use view::prelude::*;
use view::{Paged, Task};

use crate::Settings;
use crate::actions::ended;
use crate::queries::{Account, Agent, Seat};

const BLOCKED: u64 = 20;

#[derive(Default)]
pub(crate) struct Governed {
    pub(crate) trust: Option<Entity<Trust>>,
    /// Whom an act about landed, until the page has read what it did.
    landed: BTreeMap<AccountNumber, Task<()>>,
    operators: Reread<Vec<AccountNumber>>,
    reports: Reread<Reports>,
    blocked: Option<Paged<(AccountNumber, Card), Settings>>,
    pub(crate) deleting: Option<Deleting>,
}

/// What was reported and nobody settled, and the page that lists it.
#[derive(PartialEq)]
struct Reports {
    waiting: u64,
    link: Option<String>,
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
        self.kind == identity_contract::Kind::User
    }

    pub(crate) fn ends_with_it(&self) -> Vec<AccountNumber> {
        let agents = self.standing_agents().map(|agent| agent.number);
        agents.chain(self.computers.iter().copied()).collect()
    }

    pub(crate) fn standing_agents(&self) -> impl Iterator<Item = &Agent> {
        (self.agents.iter()).filter(|agent| agent.standing() != Standing::Revoked)
    }
}

impl Settings {
    pub(crate) fn person(&self) -> Option<&Account> {
        match self.account.ready()? {
            Some(Seat::Account(account)) => Some(account).filter(|account| account.is_a_person()),
            _ => None,
        }
    }

    pub(crate) fn blocked(&self) -> Option<&Paged<(AccountNumber, Card), Settings>> {
        self.governed.blocked.as_ref()
    }

    // How many others run the network beside the reader, and how many reports nobody settled:
    // nothing to whoever does not run it, or where nothing is reported.
    pub(crate) fn runs(&self) -> Option<(usize, u64)> {
        let new = self.governed.reports.ready()?.waiting;
        let operators = self.governed.operators.ready()?;
        Some((operators.len().saturating_sub(1), new))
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
                    let blocked = host.query(ask::Blocked { by, page }).await?;
                    Ok((blocked.items, blocked.next))
                }
            },
            |view: &mut Settings| view.governed.blocked.as_mut(),
            cx,
        ));
        self.read_operators(cx);
    }

    fn read_operators(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.governed.operators,
            |_, reading| {
                let host = reading.host();
                async move { host.query_all(|page| ask::Operators { page }).await }
            },
            Self::read_operators,
            Self::read_reports,
        );
    }

    fn read_reports(&mut self, cx: &mut Context<Self>) {
        let operators = self.governed.operators.ready();
        let operates = (operators.zip(self.session.account))
            .is_some_and(|(operators, account)| operators.contains(&account));
        if !operates {
            self.governed.reports = Reread::default();
            return cx.notify();
        }
        cx.reread(
            self,
            |view| &mut view.governed.reports,
            |view, reading| {
                let (host, chain) = (reading.host(), view.session.chain_id.clone());
                async move {
                    let keeper = host.seat(messaging_trait::NAME);
                    let (keeper, reported) = futures::try_join!(keeper, host.query(Reported))?;
                    let path: Vec<&str> = reported.path.iter().map(String::as_str).collect();
                    Ok(Reports {
                        waiting: reported.waiting,
                        link: ducklink::mint(&chain, &keeper, &path),
                    })
                }
            },
            Self::read_reports,
        );
    }

    pub(crate) fn reports_link(&self) -> Option<String> {
        self.governed.reports.ready()?.link.clone()
    }

    pub(crate) fn open_reports(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.reports_link() {
            cx.host().open_link(&link);
        }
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
        let sent = ended(cx.host(), Op::RevokeMany { accounts });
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
