//! What is done as the reader without their yes: whose requests nobody asks them about, with the
//! list that finds one more by name, what they entrusted and to whom, and what was done. It is read
//! while its page is shown, and only the reader's own.
use identity_contract::{
    AccountNumber, AgreedAhead, AgreedWith, Contract, DoneFor, Entrusted, Holder, NamedOp, Op, ask,
};
use identity_role::Nature;
use std::collections::BTreeMap;
use store::PageRequest;
use view::accounts::Found;
use view::host::Ended;
use view::prelude::*;
use view::{Paged, Task, TextField};

use crate::Members;

pub(crate) const ADD: &str = "approvals/auto/add";

const DONE: u64 = 10;

/// Sends an op only identity's own screen knows.
pub(crate) async fn ended(host: Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<Contract>>(op).await;
    host.ended(identity_contract::PROGRAM, answer).await
}

/// What a press here is about, one at a time each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Press {
    /// Whose requests the person isn't asked about.
    Unasked,
    TakesBack(Holder),
}

/// The list of whom the person may add, while it is open.
#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
}

impl Picking {
    pub(crate) fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

#[derive(Default)]
pub(crate) struct Acting {
    /// Whose it is read, none while its page isn't shown.
    of: Option<AccountNumber>,
    agreed: Reread<Option<AgreedAhead>>,
    pub(crate) picking: Option<Picking>,
    pub(crate) people: Found,
    entrusted: Reread<Vec<Entrusted>>,
    done: Option<Paged<DoneFor, Members>>,
    out: BTreeMap<Press, Task<()>>,
    refused: BTreeMap<Press, String>,
}

/// Whom ops are entrusted to, which, and whether they may be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) to: Holder,
    pub(crate) ops: Vec<NamedOp>,
    pub(crate) stands: bool,
}

impl Acting {
    /// Why one of the reads the section shows was refused.
    pub(crate) fn failed(&self) -> Option<&Error> {
        self.agreed.failed().or_else(|| self.entrusted.failed())
    }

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

    /// Whose requests go through without the person's yes.
    pub(crate) fn unasked(&self) -> Option<&[AgreedWith]> {
        let agreed = self.agreed.ready()?.as_ref();
        let others = agreed.map(|agreed| agreed.others.as_slice());
        Some(others.unwrap_or_default())
    }

    pub(crate) fn done(&self) -> Option<&Paged<DoneFor, Members>> {
        self.done.as_ref().filter(|done| !done.rows().is_empty())
    }

    pub(crate) fn is_busy(&self, press: Press) -> bool {
        self.out.contains_key(&press)
    }

    /// Lets go of why a press was not done here: what it was for has changed since, as once the person
    /// approved it on another device.
    fn forget(&mut self, press: Press) {
        self.refused.remove(&press);
    }

    pub(crate) fn problem(&self, press: Press) -> Option<&str> {
        self.refused.get(&press).map(String::as_str)
    }
}

/// The app's own page of how this device checks the person and when, by the key `host.pages` names it by.
const ITS_CHECK: &str = "check";

impl Members {
    /// No program reads or changes how a device checks its person: where the app has a page for it, this one leads there.
    pub(crate) fn follow_its_check(&mut self, cx: &mut Context<Self>) {
        cx.follow::<WatchHostPages>((), |view, pages, cx| match pages {
            Ok(HostPages { pages }) => {
                view.its_check = pages.into_iter().find(|page| page.key == ITS_CHECK);
                cx.notify();
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the app's own pages", &refused),
        })
        .detach();
    }

    pub(crate) fn show_its_check(&mut self, cx: &mut Context<Self>) {
        cx.host()
            .notify::<HostShow>(Place::Page(ITS_CHECK.to_owned()));
    }

    /// Reads it while its page is shown to somebody with an account, and rests it otherwise; a write
    /// on its way goes on.
    pub(crate) fn follow_acting(&mut self, is_shown: bool, cx: &mut Context<Self>) {
        let of = self.me.filter(|_| is_shown);
        if self.acting.of != of {
            self.acting.of = of;
            self.read_acting(cx);
        }
    }

    pub(crate) fn read_acting(&mut self, cx: &mut Context<Self>) {
        let acting = &mut self.acting;
        acting.people = Found::who_answer();
        acting.picking = None;
        acting.agreed = Reread::default();
        acting.entrusted = Reread::default();
        acting.done = None;
        let Some(account) = acting.of else {
            return;
        };
        acting.done = Some(Paged::new(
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
            |view: &mut Members| view.acting.done.as_mut(),
            cx,
        ));
        self.read_entrusted(cx);
        self.read_agreed(cx);
    }

    fn read_entrusted(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.acting.of else {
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
        let Some(account) = self.acting.of else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.acting.agreed,
            ask::AgreedAhead { account },
            |agreed| agreed.and_then(|agreed| agreed.read()),
            |view, _| view.acting.forget(Press::Unasked),
        );
    }

    pub(crate) fn take_back(&mut self, held: Held, cx: &mut Context<Self>) {
        let Held { to, ops, .. } = held;
        self.send_op(Press::TakesBack(to), Op::TakeBack { to, ops }, cx);
    }

    pub(crate) fn ask_about_everyone(&mut self, cx: &mut Context<Self>) {
        self.send_op(Press::Unasked, Op::AskMeAgain, cx);
    }

    pub(crate) fn add_unasked(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        self.acting.picking = None;
        self.send_op(Press::Unasked, Op::AgreeAheadTo { by: account }, cx);
    }

    pub(crate) fn ask_about(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        let all = Op::TakeBack {
            to: Holder::Account(account),
            ops: Vec::new(),
        };
        self.send_op(Press::Unasked, all, cx);
    }

    /// Who may be added: a person or an agent of this network that isn't listed, by the name typed.
    pub(crate) fn may_be_added(&self) -> Vec<AccountNumber> {
        let listed = self.acting.unasked().unwrap_or_default();
        let me = self.me;
        let faces = self.acting.people.faces().iter();
        let of_here = faces
            .filter(|face| matches!(face.nature(), Some(Nature::Person | Nature::Agent { .. })));
        let numbers = of_here.map(|face| face.number);
        let others = numbers.filter(|number| Some(*number) != me);
        others
            .filter(|number| listed.iter().all(|other| other.account != *number))
            .collect()
    }

    pub(crate) fn toggle_adding(&mut self, cx: &mut Context<Self>) {
        self.acting.picking = match self.acting.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    pub(crate) fn place_adding(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.acting.picking.as_mut();
        let Some(open) = unplaced.filter(|open| open.over.is_none()) else {
            return;
        };
        open.over = Some(over);
        window.focus(design::picker_search(ADD));
        cx.notify();
    }

    pub(crate) fn move_in_adding(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.acting.picking {
            open.active = index;
        }
        cx.notify();
    }

    pub(crate) fn enter_adding(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.acting.picking else {
            return;
        };
        let (on, typed) = (open.active, open.typed());
        let is_told = !typed.is_empty() && self.acting.people.is_of(&typed);
        let picks_somebody_unseen = on == 0 && !is_told;
        if picks_somebody_unseen {
            return;
        }
        if let Some(account) = self.may_be_added().get(on).copied() {
            self.add_unasked(account, cx);
        }
    }

    pub(crate) fn look_for_whom_to_add(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.acting.picking else {
            self.acting.people.close();
            return;
        };
        let typed = open.typed();
        Found::look(
            self,
            &typed,
            cx,
            |view| &mut view.acting.people,
            |view| &mut view.accounts,
        );
    }

    pub(crate) fn look_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(design::picker_search(ADD));
        Found::show_more(
            self,
            cx,
            |view| &mut view.acting.people,
            |view| &mut view.accounts,
        );
    }

    fn send_op(&mut self, press: Press, op: Op, cx: &mut Context<Self>) {
        let sent = ended(cx.host(), op);
        self.send_acting(press, sent, |view| view.results.say(say!(saved)), cx);
    }

    /// Hears how what a press `sent` ended, and has `landed` say so once that stands on the page.
    pub(crate) fn send_acting(
        &mut self,
        press: Press,
        sent: impl Future<Output = Ended> + 'static,
        landed: fn(&mut Self),
        cx: &mut Context<Self>,
    ) {
        if self.acting.is_busy(press) {
            return;
        }
        let hears = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.acting.out.remove(&press);
            match design::ended(&ended) {
                None => {
                    let shown = cx.once_read_anew(move |view, cx| {
                        view.acting.out.remove(&press);
                        landed(view);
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
