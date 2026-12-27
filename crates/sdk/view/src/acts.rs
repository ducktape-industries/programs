//! A view's acts: what it offers to run now (`host.acts`), each under an id of the view's own, and
//! the runs the app hands back (`host.act_runs`), each answered once after its act (`host.act_ran`).
use std::collections::BTreeMap;

use crate::host::Host;
use crate::methods::{
    ActInput, ActOffer, ActOutcome, ActRan, ActRun, ActsOffered, AnswerActRun, Method, OfferActs,
    WatchActRuns,
};
use crate::{Context, View, Words, says};

const GONE: Words = Words::new(
    "this act is no longer offered",
    "이제 할 수 없는 동작입니다",
);

/// One act as its view names it: `id` names one target and one action, never another, so a run
/// acts on what its id names, whatever the screen shows by then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act {
    pub id: String,
    pub target: String,
    pub name: String,
    pub place: String,
    pub inputs: Vec<ActInput>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Hosting {
    #[default]
    Asking,
    Takes,
    Not,
}

/// What a view offers and what the app holds of it: started from `attach`, handed the whole list
/// whenever it may have moved, and told when `host.session` moves, as the app drops it then.
#[derive(Default)]
pub struct Acts {
    hosting: Hosting,
    wanted: Vec<Act>,
    keys: BTreeMap<String, u64>,
    ids: BTreeMap<u64, String>,
    offered: BTreeMap<u64, ActOffer>,
    sent: bool,
}

type Ran<V> = fn(&mut V, String, Vec<String>, Running, &mut Context<V>);

impl Acts {
    pub fn start<V: View>(cx: &mut Context<V>, acts: fn(&mut V) -> &mut Acts, ran: Ran<V>) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |this, cx| {
            let hosted = hosted.await.unwrap_or_default();
            let offers = hosted.has(<OfferActs as Method>::KIND);
            let runs = hosted.has(<WatchActRuns as Method>::KIND);
            let answers = hosted.has(<AnswerActRun as Method>::KIND);
            let takes = [offers, runs, answers].into_iter().all(|has| has);
            let _ = this.update(cx, |view, cx| {
                let host = cx.host();
                let kept = acts(view);
                match takes {
                    true => kept.hosting = Hosting::Takes,
                    false => kept.hosting = Hosting::Not,
                }
                if !takes {
                    return;
                }
                kept.send(&host);
                cx.follow::<WatchActRuns>((), move |view, run, cx| match run {
                    Ok(run) => {
                        let host = cx.host();
                        if let Some((id, values)) = acts(view).take(run.clone(), &host) {
                            ran(view, id, values, Running::new(host, run.run), cx);
                        }
                    }
                    Err(refusal) => cx.log_refused("the runs of this view's acts", &refusal),
                })
                .detach();
            });
        })
        .detach();
    }

    pub fn offer(&mut self, acts: Vec<Act>, host: &Host) {
        self.wanted = acts;
        if self.hosting == Hosting::Takes {
            self.send(host);
        }
    }

    pub fn moved(&mut self) {
        self.sent = false;
        self.offered.clear();
    }

    fn key(&mut self, id: &str) -> u64 {
        if let Some(key) = self.keys.get(id) {
            return *key;
        }
        let key = self.keys.len() as u64 + 1;
        self.keys.insert(id.to_owned(), key);
        self.ids.insert(key, id.to_owned());
        key
    }

    fn send(&mut self, host: &Host) {
        let wanted = std::mem::take(&mut self.wanted);
        let now: BTreeMap<u64, ActOffer> = (wanted.iter())
            .map(|act| {
                let key = self.key(&act.id);
                let offer = ActOffer {
                    key,
                    target: act.target.clone(),
                    name: act.name.clone(),
                    place: act.place.clone(),
                    inputs: act.inputs.clone(),
                };
                (key, offer)
            })
            .collect();
        self.wanted = wanted;
        let offered = match self.sent {
            false => ActsOffered {
                whole: true,
                put: self.in_order(&now),
                gone: Vec::new(),
            },
            true => ActsOffered {
                whole: false,
                put: (self.in_order(&now).into_iter())
                    .filter(|offer| self.offered.get(&offer.key) != Some(offer))
                    .collect(),
                gone: (self.offered.keys())
                    .filter(|key| !now.contains_key(key))
                    .copied()
                    .collect(),
            },
        };
        let unmoved = self.sent && offered.put.is_empty() && offered.gone.is_empty();
        self.offered = now;
        self.sent = true;
        if !unmoved {
            host.notify::<OfferActs>(offered);
        }
    }

    fn in_order(&self, now: &BTreeMap<u64, ActOffer>) -> Vec<ActOffer> {
        (self.wanted.iter())
            .filter_map(|act| now.get(self.keys.get(&act.id)?).cloned())
            .collect()
    }

    fn take(&self, run: ActRun, host: &Host) -> Option<(String, Vec<String>)> {
        let offered = self.offered.get(&run.key);
        let id = self.ids.get(&run.key).cloned();
        let Some((id, offer)) = id.zip(offered) else {
            Running::new(host.clone(), run.run).refused(GONE.into());
            return None;
        };
        if run.values.len() != offer.inputs.len() {
            let wants = offer.inputs.len();
            let reason = says!(
                format!("this act takes {wants} values, in order"),
                format!("값 {wants}개를 차례대로 받습니다")
            );
            Running::new(host.clone(), run.run).refused(reason);
            return None;
        }
        Some((id, run.values))
    }
}

/// One run handed the view, answered once after its act: done, refused, or let go when dropped.
pub struct Running {
    host: Host,
    run: u64,
    answered: bool,
}

impl Running {
    fn new(host: Host, run: u64) -> Self {
        Self {
            host,
            run,
            answered: false,
        }
    }

    pub fn done(mut self, said: String) {
        self.answer(ActOutcome::Done(said));
    }

    pub fn refused(mut self, reason: String) {
        self.answer(ActOutcome::Refused(reason));
    }

    fn answer(&mut self, outcome: ActOutcome) {
        if std::mem::replace(&mut self.answered, true) {
            return;
        }
        let ran = ActRan {
            run: self.run,
            outcome,
        };
        self.host.notify::<AnswerActRun>(ran);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.answer(ActOutcome::Cancelled);
    }
}
