//! What the opened task's conversation asks of the view around it: the task's steps a page at a time,
//! each ask read with what forge says of its changes and answered once. One that is refused is
//! answered as unread, and once it can be read the conversation is told to ask again.
use std::collections::BTreeMap;

use ::task_contract::Step;
use conversations_contract::Address;
use conversations_contract::frame::{
    self, LANDED, Landed, ROWS, RowsAsk, THREAD_OPEN, ThreadOpened,
};
use view::methods::{FrameAnswer, FrameAnswering};
use view::prelude::*;
use view::renamed::Names;

use crate::Tasks;
use crate::read::steps_down;
use crate::told::{Fact, Told, read_all};

/// A page of steps and what forge says of them.
#[derive(Clone, PartialEq)]
struct Page {
    steps: Vec<Step>,
    next: Option<Vec<u8>>,
    found: Vec<(Fact, String)>,
}

struct Asked {
    refused: bool,
    _read: Task<()>,
}

#[derive(Default)]
pub(crate) struct Steps {
    held: crate::rows::Held,
    told: Told,
    /// How many steps the task had when the conversation last heard of them.
    counted: Option<u32>,
    asks: BTreeMap<u64, Asked>,
}

async fn read(
    host: Host,
    chain: String,
    task: u32,
    ask: RowsAsk,
    told: Told,
) -> Result<Page, Error> {
    let mut names = Names::default();
    let (steps, next) = steps_down(&host, &mut names, task, ask).await?;
    let found = read_all(&host, &mut names, &chain, told.wanted(&steps)).await;
    Ok(Page { steps, next, found })
}

fn answer(ask: u64, body: Vec<u8>, cx: &mut Context<Tasks>) {
    let answered = cx.host().ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}

impl Tasks {
    fn talk_at(&self) -> Option<Address> {
        let task = ::task_contract::resource(self.opened?);
        Some(Address::in_thread(task, None))
    }

    pub(crate) fn talk_link(&self) -> Option<String> {
        let chain = self.chain.as_ref()?;
        let path = conversations_contract::link::path(&self.talk_at()?, self.open.landing);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, conversations_contract::PROGRAM, &path)
    }

    pub(crate) fn frame_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        if asked.kind == LANDED {
            return self.landed(frame::decode::<Landed>(&asked.body), cx);
        }
        let Some(ask) = asked.ask else {
            return;
        };
        if asked.kind == THREAD_OPEN {
            return answer(ask, frame::encode(&ThreadOpened::Below), cx);
        }
        let rows_ask = match asked.kind == ROWS {
            true => frame::decode::<RowsAsk>(&asked.body),
            false => None,
        };
        match rows_ask {
            Some(rows_ask) => self.rows_asked(ask, rows_ask, cx),
            None => answer(ask, Vec::new(), cx),
        }
    }

    fn landed(&mut self, landed: Option<Landed>, cx: &mut Context<Self>) {
        let taken = landed.is_some_and(|landed| {
            Some(landed.at) == self.talk_at() && Some(landed.seq) == self.open.landing
        });
        if taken {
            self.open.landing = None;
            cx.notify();
        }
    }

    fn rows_asked(&mut self, ask: u64, wanted: RowsAsk, cx: &mut Context<Self>) {
        let (Some(task), Some(chain)) = (self.opened, self.chain.clone()) else {
            return answer(ask, Vec::new(), cx);
        };
        let read = cx.keep(
            move |view: &mut Tasks, reading| {
                let told = view.open.steps.told.clone();
                read(reading.host(), chain.clone(), task, wanted.clone(), told)
            },
            move |view, page, cx| view.rows_read(ask, page, cx),
        );
        let asked = Asked {
            refused: false,
            _read: read,
        };
        self.open.steps.asks.insert(ask, asked);
    }

    fn rows_read(&mut self, ask: u64, page: Result<Page, Error>, cx: &mut Context<Self>) {
        let steps = &mut self.open.steps;
        let was_refused = steps.asks.get(&ask).is_some_and(|asked| asked.refused);
        match (page, was_refused) {
            (Ok(page), false) => {
                steps.asks.remove(&ask);
                steps.told.keep(page.found);
                let labels = &self.open.labels;
                let label = |link: &str| labels.shown(link);
                let rows = (steps.held).page(page.steps, page.next, &label, &steps.told);
                answer(ask, frame::encode(&rows), cx);
            }
            (Ok(_), true) => self.ask_rows_again(cx),
            (Err(refusal), false) => {
                if let Some(asked) = steps.asks.get_mut(&ask) {
                    asked.refused = true;
                }
                cx.log_refused("the task's steps", &refusal);
                answer(ask, Vec::new(), cx);
            }
            (Err(_), true) => {}
        }
    }

    fn ask_rows_again(&mut self, cx: &mut Context<Self>) {
        self.open.steps.asks.retain(|_, asked| !asked.refused);
        self.rows_rev += 1;
        cx.notify();
    }

    pub(crate) fn count_steps(&mut self, cx: &mut Context<Self>) {
        let count = self.open.head().map(|task| task.steps);
        let before = std::mem::replace(&mut self.open.steps.counted, count);
        let has_moved = before.is_some() && before != count;
        if has_moved {
            self.ask_rows_again(cx);
        }
    }

    /// The conversation waits for each ask to be answered before it asks another, so one whose
    /// task is let go is answered as unread.
    pub(crate) fn leave_asks(&mut self, cx: &mut Context<Self>) {
        for (ask, asked) in std::mem::take(&mut self.open.steps.asks) {
            if !asked.refused {
                answer(ask, Vec::new(), cx);
            }
        }
    }
}
