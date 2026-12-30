//! Who can act as the person here: whose requests nobody asks them about and the switch for that, what
//! they entrusted and to whom, the press that takes it back, and what was done as them.
use identity_contract::{
    AccountNumber, AgreedAhead, AgreedWith, DoneFor, Entrusted, Face, Holder, NamedOp, Op,
    PageRequest, Sort, ask,
};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{Paged, Task};

use crate::Settings;
use crate::actions::ended;

const DONE: u64 = 10;

/// What a press here is about, one at a time each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Press {
    /// Whose requests the person isn't asked about.
    Unasked,
    TakesBack(Holder),
}

#[derive(Default)]
pub(crate) struct Acting {
    agreed: Reread<Option<AgreedAhead>>,
    near: Reread<Near>,
    entrusted: Reread<Vec<Entrusted>>,
    done: Option<Paged<DoneFor, Settings>>,
    out: BTreeMap<Press, Task<()>>,
    refused: BTreeMap<Press, String>,
}

/// Whom the switch names as it is turned on: beside an owner of the network the other owners, and the
/// agents under them and under the person that count only by name (`ToName`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Near {
    owners: Vec<AccountNumber>,
    agents: Vec<AccountNumber>,
}

/// The switch as it stands, and whom it covers or would.
pub(crate) struct Unasked {
    pub(crate) on: bool,
    /// Off: whether it would cover the network's other owners.
    pub(crate) with_owners: bool,
    /// On: whom the person named, save the agents under them or under somebody else named.
    pub(crate) others: Vec<AgreedWith>,
}

/// Whom ops are entrusted to, which, and whether they may be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) to: Holder,
    pub(crate) ops: Vec<NamedOp>,
    pub(crate) stands: bool,
}

impl Acting {
    pub(crate) fn holders(&self) -> Option<Vec<Held>> {
        let mut holders = BTreeMap::<Holder, Held>::new();
        let entrusted = self.entrusted.ready()?.iter();
        for entrusted in entrusted {
            let held = holders.entry(entrusted.to).or_insert_with(|| Held {
                to: entrusted.to,
                ops: Vec::new(),
                stands: true,
            });
            held.ops.push(entrusted.op.clone());
            held.stands &= entrusted.stands;
        }
        Some(holders.into_values().collect())
    }

    pub(crate) fn unasked(&self) -> Option<Unasked> {
        let near = self.near.ready()?;
        let agreed = self.agreed.ready()?.as_ref();
        let others = agreed.map(|agreed| agreed.others.clone());
        let mut others = others.unwrap_or_default();
        others.retain(|other| other.under.is_none());
        Some(Unasked {
            on: agreed.is_some(),
            with_owners: !near.owners.is_empty(),
            others,
        })
    }

    pub(crate) fn done(&self) -> Option<&Paged<DoneFor, Settings>> {
        self.done.as_ref().filter(|done| !done.rows().is_empty())
    }

    pub(crate) fn is_busy(&self, press: Press) -> bool {
        self.out.contains_key(&press)
    }

    pub(crate) fn problem(&self, press: Press) -> Option<&str> {
        self.refused.get(&press).map(String::as_str)
    }
}

impl Settings {
    pub(crate) fn read_acting(&mut self, cx: &mut Context<Self>) {
        self.acting = Acting::default();
        let Some(account) = self.session.account else {
            return;
        };
        self.acting.done = Some(Paged::new(
            move |reading, after| {
                let page = PageRequest {
                    after,
                    limit: Some(DONE),
                };
                let host = reading.host();
                async move {
                    let done = host.query(ask::DoneFor { account, page }).await?;
                    let acts: Vec<DoneFor> =
                        done.items.iter().filter_map(|act| act.read()).collect();
                    Ok((acts, done.next))
                }
            },
            |view: &mut Settings| view.acting.done.as_mut(),
            cx,
        ));
        self.read_entrusted(cx);
        self.read_agreed(cx);
        self.read_near(cx);
    }

    fn read_entrusted(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.acting.entrusted,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let entrusted = host
                        .query_all(move |page| ask::Entrusted { account, page })
                        .await?;
                    Ok(entrusted.iter().filter_map(|held| held.read()).collect())
                }
            },
            Self::read_entrusted,
        );
    }

    fn read_agreed(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.acting.agreed,
            ask::AgreedAhead { account },
            |agreed| agreed.and_then(|agreed| agreed.read()),
            |_, _| {},
        );
    }

    fn read_near(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.acting.near,
            move |_, reading| {
                let host = reading.host();
                async move { near(host, account).await }
            },
            Self::read_near,
        );
    }

    pub(crate) fn take_back(&mut self, held: Held, cx: &mut Context<Self>) {
        let Held { to, ops, .. } = held;
        self.send_acting(Press::TakesBack(to), Op::TakeBack { to, ops }, cx);
    }

    pub(crate) fn be_unasked(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(near) = self.acting.near.ready() else {
            return;
        };
        let op = match on {
            true => Op::AgreeAhead {
                others: [near.owners.as_slice(), &near.agents].concat(),
            },
            false => Op::AskMeAgain,
        };
        self.send_acting(Press::Unasked, op, cx);
    }

    pub(crate) fn ask_about(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        let Some(Some(agreed)) = self.acting.agreed.ready() else {
            return;
        };
        let others = agreed.others.iter();
        let others = others.filter(|other| other.under != Some(account));
        let others = others.map(|other| other.account);
        let others = others.filter(|other| *other != account).collect();
        self.send_acting(Press::Unasked, Op::AgreeAhead { others }, cx);
    }

    fn send_acting(&mut self, press: Press, op: Op, cx: &mut Context<Self>) {
        if self.acting.is_busy(press) {
            return;
        }
        let sent = ended(cx.host(), op);
        let hears = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.acting.out.remove(&press);
            match design::ended(&ended) {
                None => {
                    let shown = cx.once_read_anew(move |view, cx| {
                        view.acting.out.remove(&press);
                        view.results.say(say!(saved));
                        cx.notify();
                    });
                    view.acting.out.insert(press, shown);
                }
                Some(_) if ended.is_declined() => {}
                Some(problem) => {
                    view.acting.refused.insert(press, problem);
                }
            }
            cx.notify();
        });
        self.acting.refused.remove(&press);
        self.acting.out.insert(press, hears);
        cx.notify();
    }

    pub(crate) fn more_done(&mut self, cx: &mut Context<Self>) {
        if let Some(done) = &mut self.acting.done {
            done.more(cx);
        }
    }
}

async fn near(host: Host, account: AccountNumber) -> Result<Near, Error> {
    let mut owners = match host.query(ownership_contract::ask::Owners).await? {
        Some(group) => {
            host.query_all(move |page| ownership_contract::ask::Members { group, page })
                .await?
        }
        None => Vec::new(),
    };
    if !owners.contains(&account) {
        owners.clear();
    }
    let mut owners = who_ask(&host, owners).await?;
    owners.retain(|owner| *owner != account);
    let mut under = vec![account];
    under.extend(&owners);
    let agents = host.query(ask::ToName { under }).await?;
    Ok(Near { owners, agents })
}

/// Which of these can ask a person for something: the people and the agents, not a computer's account
/// or a program's own.
async fn who_ask(host: &Host, accounts: Vec<AccountNumber>) -> Result<Vec<AccountNumber>, Error> {
    if accounts.is_empty() {
        return Ok(accounts);
    }
    let faces = host.query(ask::Faces { accounts }).await?;
    let faces = faces.iter().flatten().filter_map(|face| face.read());
    let asks =
        |face: &Face| !face.revoked && matches!(Sort::of(&face.kind), Sort::Person | Sort::Agent);
    Ok(faces.filter(asks).map(|face| face.number).collect())
}
