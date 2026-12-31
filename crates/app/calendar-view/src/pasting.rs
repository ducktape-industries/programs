//! A calendar brought here by its address: what the apps of this network make of it, the press that has
//! one bring it, what is in it then, and the press that puts it on everybody's days. Whoever turns back
//! before that takes back only what this paste began.
use calendar_contract::{Brought, Listed, PageRequest, Takes, ask};
use view::design;
use view::methods::BulkStep;
use view::prelude::*;

use crate::Calendar;
use crate::days::{Day, written};
use crate::held::Thing;
use crate::offers::Over;
use crate::sends::{ActId, Then};

/// What of it is shown before it stands on the days: the first of the next two months.
const DAYS_AHEAD: Day = 60;
const LOOKED_AT: u64 = 200;
const FIRST: usize = 3;

/// What was sent from here to have an address brought: to which program, and for which words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Began {
    program: String,
    words: String,
    act: ActId,
}

#[derive(Default)]
pub(crate) struct Pasting {
    pub(crate) typed: TextField,
    /// The words that were looked at.
    asked: Option<String>,
    takes: Reread<Vec<Takes>>,
    next: Reread<Vec<Listed>>,
    began: Option<Began>,
    pub(crate) refused: Option<String>,
}

impl Pasting {
    /// What each program makes of it. None until they were asked and answered.
    pub(crate) fn takes(&self) -> Option<&[Takes]> {
        self.asked.as_ref()?;
        self.takes.ready().map(Vec::as_slice)
    }

    pub(crate) fn is_looking(&self) -> bool {
        self.asked.is_some() & self.takes.ready().is_none() & self.takes.failed().is_none()
    }

    pub(crate) fn why_not(&self) -> Option<String> {
        let failed = self.takes.failed().map(|why| why.message.clone());
        self.refused.clone().or(failed)
    }

    fn brought(&self) -> impl Iterator<Item = &Brought> {
        let takes = self.takes().unwrap_or_default().iter();
        takes.filter_map(|takes| match takes {
            Takes::Here(brought) => Some(brought),
            Takes::ByOp { .. } | Takes::Not { .. } => None,
        })
    }

    /// The list of what was brought, which can stand on the days.
    fn list(&self) -> Option<String> {
        let mut lists = self.brought().filter_map(|brought| brought.list.as_ref());
        lists.find_map(|list| Some(list.read()?.address))
    }

    /// The first of what is in it from today on. None until it is read.
    pub(crate) fn first(&self) -> Option<&[Listed]> {
        let next = self.next.ready()?;
        Some(&next[..next.len().min(FIRST)])
    }

    /// The links of the programs that make something of it, for their names and icons.
    pub(crate) fn programs(&self) -> Vec<&str> {
        let takes = self.takes().unwrap_or_default().iter();
        let programs = takes.map(|takes| match takes {
            Takes::ByOp { program, .. } | Takes::Not { program, .. } => program.as_str(),
            Takes::Here(brought) => brought.program.as_str(),
        });
        programs.collect()
    }

    /// Whether this act was to have it brought, which it is no more once it didn't go through.
    pub(crate) fn was_told(&mut self, act: ActId) -> bool {
        self.began.take_if(|began| began.act == act).is_some()
    }
}

fn step(program: &str, op: Vec<u8>) -> BulkStep {
    BulkStep {
        target: program.to_owned(),
        body: op,
        fills: Vec::new(),
    }
}

impl Calendar {
    pub(crate) fn asks_for_an_address(&mut self, cx: &mut Context<Self>) {
        self.pasting = Pasting::default();
        self.over = Some(Over::Address);
        cx.notify();
    }

    /// Asks what the programs make of what was typed. What another address had brought here is let go.
    pub(crate) fn looks_at_the_address(&mut self, cx: &mut Context<Self>) {
        let words = self.pasting.typed.text().trim().to_owned();
        let is_asked = self.pasting.asked.as_deref() == Some(words.as_str());
        let Some(reader) = self.account.filter(|_| !words.is_empty()) else {
            return;
        };
        if is_asked & self.pasting.why_not().is_none() {
            return;
        }
        let last = std::mem::take(&mut self.pasting);
        self.pasting.typed = last.typed;
        self.takes_back(last.began, cx);
        self.pasting.asked = Some(words.clone());
        cx.stand(
            self,
            |view| &mut view.pasting.takes,
            ask::Pasted { words, reader },
            |takes| takes.iter().filter_map(|takes| takes.read()).collect(),
            Self::looks_into_what_came,
        );
        cx.notify();
    }

    fn looks_into_what_came(&mut self, cx: &mut Context<Self>) {
        self.asks_of_links(cx);
        cx.notify();
        let Some((list, zone)) = self.pasting.list().zip(self.zone()) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.pasting.next,
            ask::Days {
                from: written(self.today),
                to: written(self.today + DAYS_AHEAD),
                zone: zone.to_owned(),
                of: Vec::new(),
                lists: vec![list],
                page: PageRequest::resume(None, LOOKED_AT),
            },
            |days| {
                let things = days.items.iter().filter_map(|item| Thing::of(item.read()?));
                let listed = things.filter_map(|thing| match thing {
                    Thing::Listed(listed) => Some(listed),
                    Thing::Event(_) => None,
                });
                listed.collect()
            },
            |_, cx| cx.notify(),
        );
    }

    /// Sends a program the op by which it brings what the address leads to.
    pub(crate) fn has_it_brought(&mut self, program: String, op: Vec<u8>, cx: &mut Context<Self>) {
        let Some(words) = self.pasting.asked.clone() else {
            return;
        };
        self.pasting.refused = None;
        let act = self.sends(vec![step(&program, op)], Then::Nothing, cx);
        self.pasting.began = Some(Began {
            program,
            words,
            act,
        });
    }

    /// Has what was begun here let go of again: at once where it was brought, else as soon as it is.
    fn takes_back(&mut self, began: Option<Began>, cx: &mut Context<Self>) {
        let Some(began) = began else {
            return;
        };
        let has_ended = self
            .sends
            .turns_back(began.act, Then::LetsGo(began.clone()));
        if has_ended {
            self.lets_go_of_what_came(began, cx);
        }
    }

    /// Asks the program that brought it by which op it is let go of, and sends that.
    pub(crate) fn lets_go_of_what_came(&mut self, began: Began, cx: &mut Context<Self>) {
        let Some(reader) = self.account else {
            return;
        };
        let Began { program, words, .. } = began;
        let asked = cx.host().query(ask::Pasted { words, reader });
        cx.hear(asked, move |view, takes, cx| {
            let takes = match takes {
                Ok(takes) => takes,
                Err(refused) => return view.refuses(design::sentence(&refused)),
            };
            let mut takes = takes.iter().filter_map(|takes| takes.read());
            let lets_go = takes.find_map(|takes| match takes {
                Takes::Here(brought) if brought.program == program => brought.lets_go,
                _ => None,
            });
            if let Some(op) = lets_go {
                view.sends(vec![step(&program, op)], Then::Nothing, cx);
            }
            cx.notify();
        })
        .detach();
    }

    /// Puts what was brought on everybody's days, and goes back to what stands on them.
    pub(crate) fn shows_what_came(&mut self, list: String, cx: &mut Context<Self>) {
        self.pasting = Pasting::default();
        self.over = Some(Over::Whose(TextField::default()));
        self.shows_a_list(list, true, cx);
    }

    /// Turns back, taking back what was begun here.
    pub(crate) fn leaves_the_address(&mut self, cx: &mut Context<Self>) {
        self.over = None;
        let last = std::mem::take(&mut self.pasting);
        self.takes_back(last.began, cx);
        cx.notify();
    }
}
