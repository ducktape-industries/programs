//! Who can act as the person here: what they entrusted and to whom, the press that takes it back,
//! votes that wait for no press of theirs, and what was done as them.
use identity_contract::{DoneFor, Entrusted, Holder, NamedOp, Op, PageRequest, ask};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{Paged, Task};

use crate::Settings;
use crate::actions::ended;

const VOTE: &str = "vote";
const DONE: u64 = 10;

#[derive(Default)]
pub(crate) struct Acting {
    entrusted: Reread<Vec<Entrusted>>,
    has_votes: Reread<bool>,
    done: Option<Paged<DoneFor, Settings>>,
    out: BTreeMap<Holder, Task<()>>,
    refused: BTreeMap<Holder, String>,
}

/// Whom ops are entrusted to, which, and whether they may be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) to: Holder,
    pub(crate) ops: Vec<NamedOp>,
    pub(crate) stands: bool,
}

fn vote() -> NamedOp {
    NamedOp {
        program: valset_contract::PROGRAM.into(),
        op: VOTE.into(),
    }
}

// The vote entrusted to the network's owners is the switch, and no row.
fn is_the_switch(entrusted: &Entrusted) -> bool {
    entrusted.to == Holder::Owners && entrusted.op == vote()
}

impl Acting {
    pub(crate) fn holders(&self) -> Option<Vec<Held>> {
        let mut holders = BTreeMap::<Holder, Held>::new();
        let entrusted = self.entrusted.ready()?.iter();
        for entrusted in entrusted.filter(|entrusted| !is_the_switch(entrusted)) {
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

    /// Whether the person's computers vote yes with no press of theirs: nothing where they have no
    /// computer that votes.
    pub(crate) fn votes_unasked(&self) -> Option<bool> {
        let on = self.entrusted.ready()?.iter().any(is_the_switch);
        let votes = self.has_votes.ready() == Some(&true);
        (on | votes).then_some(on)
    }

    pub(crate) fn done(&self) -> Option<&Paged<DoneFor, Settings>> {
        self.done.as_ref().filter(|done| !done.rows().is_empty())
    }

    pub(crate) fn is_busy(&self, to: Holder) -> bool {
        self.out.contains_key(&to)
    }

    pub(crate) fn problem(&self, to: Holder) -> Option<&str> {
        self.refused.get(&to).map(String::as_str)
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
        self.read_votes(cx);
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

    fn read_votes(&mut self, cx: &mut Context<Self>) {
        let Some(key) = design::unhex(&self.session.signer) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.acting.has_votes,
            valset_contract::ask::Voices { key },
            |voices| !voices.is_empty(),
            |_, _| {},
        );
    }

    pub(crate) fn take_back(&mut self, held: Held, cx: &mut Context<Self>) {
        let Held { to, ops, .. } = held;
        self.send_acting(to, Op::TakeBack { to, ops }, cx);
    }

    pub(crate) fn vote_unasked(&mut self, on: bool, cx: &mut Context<Self>) {
        let (to, ops) = (Holder::Owners, vec![vote()]);
        let op = match on {
            true => Op::Entrust {
                to,
                managed_by: None,
                ops,
            },
            false => Op::TakeBack { to, ops },
        };
        self.send_acting(to, op, cx);
    }

    fn send_acting(&mut self, to: Holder, op: Op, cx: &mut Context<Self>) {
        if self.acting.is_busy(to) {
            return;
        }
        let sent = ended(cx.host(), op);
        let hears = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.acting.out.remove(&to);
            match design::ended(&ended) {
                None => {
                    let shown = cx.once_read_anew(move |view, cx| {
                        view.acting.out.remove(&to);
                        view.results.say(say!(saved));
                        cx.notify();
                    });
                    view.acting.out.insert(to, shown);
                }
                Some(_) if ended.is_declined() => {}
                Some(problem) => {
                    view.acting.refused.insert(to, problem);
                }
            }
            cx.notify();
        });
        self.acting.refused.remove(&to);
        self.acting.out.insert(to, hears);
        cx.notify();
    }

    pub(crate) fn more_done(&mut self, cx: &mut Context<Self>) {
        if let Some(done) = &mut self.acting.done {
            done.more(cx);
        }
    }
}
