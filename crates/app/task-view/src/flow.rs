//! The opened task as one flow: its conversation framed at its newest, and the rows the task puts
//! among what people and agents wrote there. An ask for rows that is refused is answered as unread,
//! and once it can be read the conversation is told to ask again.
use std::collections::BTreeMap;

use conversation::frame::{
    self, Given, LANDED, Landed, ROWS, Row, RowsAsk, THREAD_OPEN, ThreadOpened,
};
use messaging_trait::Address;
use view::fitted;
use view::methods::{FrameAnswer, FrameAnswering};
use view::prelude::*;

use crate::Tasks;
use crate::measures::OpenedLook;
use crate::read::is_left_out_of_the_flow;
use crate::story::{self, Page};
use crate::ui::READING;

/// The message a route names, until the conversation says it is there.
pub(crate) enum Landing {
    /// Being told from a notice, which the flow leaves out.
    Asked {
        _read: Task<()>,
    },
    At(u64),
}

struct Asked {
    refused: bool,
    page: Option<Page>,
    _read: Task<()>,
}

#[derive(Default)]
pub(crate) struct Flow {
    asks: BTreeMap<u64, Asked>,
    /// How many steps the task had when the conversation last heard of them.
    counted: Option<u32>,
    /// The message the task was asked for in, none where it was asked for nowhere.
    asked_in: Reread<Option<Row>>,
    /// What the conversation was last told that it begins with.
    began_with: Option<Option<Row>>,
    reviewers: BTreeMap<u64, String>,
}

impl Flow {
    pub(crate) fn reviewers(&self) -> impl Iterator<Item = (u64, &str)> {
        self.reviewers
            .iter()
            .map(|(agent, link)| (*agent, link.as_str()))
    }

    /// The message the task was asked for in, once that is known: none too where it can't be read.
    fn asked_in(&self) -> Option<Option<Row>> {
        let refused = self.asked_in.failed().map(|_| None);
        self.asked_in.ready().cloned().or(refused)
    }
}

fn answer(ask: u64, body: Vec<u8>, cx: &mut Context<Tasks>) {
    let answered = cx.host().ask::<FrameAnswer>(FrameAnswering { ask, body });
    cx.spawn(async move |_, _| {
        let _ = answered.await;
    })
    .detach();
}

impl Tasks {
    pub(crate) fn land_on(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return;
        };
        let told = is_left_out_of_the_flow(cx.host().clone(), task, seq);
        let read = cx.land(told, move |view, told, cx| {
            let is_left_out = told.unwrap_or_else(|refusal| {
                cx.log_refused("the message this task was opened at", &refusal);
                false
            });
            view.open.landing = (!is_left_out).then_some(Landing::At(seq));
            cx.notify();
        });
        self.open.landing = Some(Landing::Asked { _read: read });
        self.open.named = Some(seq);
    }

    fn talk_at(&self) -> Option<Address> {
        let task = ::task_contract::resource(self.opened?);
        Some(Address::in_thread(task, None))
    }

    fn landing_at(&self) -> Option<u64> {
        match self.open.landing {
            Some(Landing::At(seq)) => Some(seq),
            Some(Landing::Asked { .. }) | None => None,
        }
    }

    pub(crate) fn talk_link(&self, seq: Option<u64>) -> Option<String> {
        let chain = self.chain.as_ref()?;
        view::talk::link_to(chain, self.talks.program()?, &self.talk_at()?, seq)
    }

    fn frame_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        if asked.kind == frame::MORE_SESSIONS {
            return self.more_sessions(cx);
        }
        if asked.kind == LANDED {
            return self.landed(frame::decode::<Landed>(&asked.body), cx);
        }
        let Some(ask) = asked.ask else {
            return;
        };
        if asked.kind == THREAD_OPEN {
            return answer(ask, frame::encode(&ThreadOpened::Below), cx);
        }
        let wanted = match asked.kind == ROWS {
            true => frame::decode::<RowsAsk>(&asked.body),
            false => None,
        };
        match wanted {
            Some(wanted) => self.rows_asked(ask, wanted, cx),
            None => answer(ask, Vec::new(), cx),
        }
    }

    fn landed(&mut self, landed: Option<Landed>, cx: &mut Context<Self>) {
        let taken = landed.is_some_and(|landed| {
            Some(landed.at) == self.talk_at() && Some(landed.seq) == self.landing_at()
        });
        if taken {
            self.open.landing = None;
            cx.notify();
        }
    }

    /// The conversation of a task whose beginning is in sight shows no word before the message the
    /// task was asked for in, so that one is read from the press on and not once rows are asked for.
    pub(crate) fn read_asked_in(&mut self, cx: &mut Context<Self>) {
        let (Some(task), Some(chain)) = (self.opened, self.chain.clone()) else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.open.flow.asked_in,
            move |_, reading| story::asked_in(reading.host(), chain, task),
            Self::read_asked_in,
            Self::asked_in_read,
        );
    }

    fn asked_in_read(&mut self, cx: &mut Context<Self>) {
        let flow = &self.open.flow;
        let says_another = flow.began_with.is_some() && flow.began_with != flow.asked_in();
        self.answer_what_is_read(cx);
        if says_another {
            self.ask_rows_again(cx);
        }
    }

    fn rows_asked(&mut self, ask: u64, wanted: RowsAsk, cx: &mut Context<Self>) {
        let Some(task) = self.opened else {
            return answer(ask, Vec::new(), cx);
        };
        let read = cx.keep(
            move |_, reading| story::read(reading.host(), task, wanted.clone()),
            move |view, page, cx| view.rows_read(ask, page, cx),
        );
        let asked = Asked {
            refused: false,
            page: None,
            _read: read,
        };
        self.open.flow.asks.insert(ask, asked);
    }

    fn rows_read(&mut self, ask: u64, page: Result<Page, Error>, cx: &mut Context<Self>) {
        let flow = &mut self.open.flow;
        let was_refused = flow.asks.get(&ask).is_some_and(|asked| asked.refused);
        match (page, was_refused) {
            (Ok(page), false) => {
                flow.reviewers.extend(page.reviewers.iter().cloned());
                if let Some(asked) = flow.asks.get_mut(&ask) {
                    asked.page = Some(page);
                }
                self.answer_what_is_read(cx);
                cx.notify();
            }
            (Ok(_), true) => self.ask_rows_again(cx),
            (Err(refusal), false) => {
                if let Some(asked) = flow.asks.get_mut(&ask) {
                    asked.refused = true;
                }
                cx.log_refused("the task's steps", &refusal);
                answer(ask, Vec::new(), cx);
            }
            (Err(_), true) => {}
        }
    }

    fn answer_what_is_read(&mut self, cx: &mut Context<Self>) {
        let flow = &mut self.open.flow;
        let asked_in = flow.asked_in();
        let is_read = |page: &mut Page| !page.reaches_the_first() || asked_in.is_some();
        let read = (flow.asks.iter_mut())
            .filter_map(|(ask, asked)| Some((*ask, asked.page.take_if(is_read)?)))
            .collect::<Vec<_>>();
        for (ask, page) in read {
            flow.asks.remove(&ask);
            if page.reaches_the_first() {
                flow.began_with = asked_in.clone();
            }
            let rows = page.rows(asked_in.clone().flatten());
            answer(ask, frame::encode(&rows), cx);
        }
    }

    pub(crate) fn ask_rows_again(&mut self, cx: &mut Context<Self>) {
        self.open.flow.asks.retain(|_, asked| !asked.refused);
        self.rows_rev += 1;
        cx.notify();
    }

    pub(crate) fn count_steps(&mut self, cx: &mut Context<Self>) {
        let count = self.open.head().map(|task| task.steps);
        let before = std::mem::replace(&mut self.open.flow.counted, count);
        let has_moved = before.is_some() && before != count;
        if has_moved {
            self.ask_rows_again(cx);
        }
    }

    /// The conversation waits for each ask to be answered before it asks another, so one whose
    /// task is let go is answered as unread.
    pub(crate) fn leave_asks(&mut self, cx: &mut Context<Self>) {
        for (ask, asked) in std::mem::take(&mut self.open.flow.asks) {
            if !asked.refused {
                answer(ask, Vec::new(), cx);
            }
        }
    }
}

fn embedded(
    view: &Tasks,
    seq: Option<u64>,
    given: &Given,
    cx: &mut Context<Tasks>,
) -> Option<view::Embed> {
    let link = view.talk_link(seq)?;
    let asked = cx
        .listener(|view: &mut Tasks, asked: &view::FrameAsked, _, cx| view.frame_asked(asked, cx));
    let frame = view::embed("task-talk-frame", link)
        .body()
        .given(frame::encode(given))
        .on_ask(asked);
    Some(frame.w_full())
}

fn with_its_rows(view: &Tasks) -> Given {
    Given {
        rows: Some(view.rows_rev),
        rows_come_first: true,
        latest: true,
        visit: view.visit.shown(),
        said_alone: true,
        ..Given::default()
    }
}

/// The opened task's flow in a card, as tall as it is.
pub(crate) fn at_its_newest(view: &Tasks, cx: &mut Context<Tasks>) -> Option<view::Embed> {
    let given = Given {
        inline: true,
        in_a_card: true,
        ..with_its_rows(view)
    };
    Some(embedded(view, None, &given, cx)?.fits())
}

/// One message of the opened task in a card. It is shown whatever it says, a line the flow leaves out too.
pub(crate) fn message(view: &Tasks, seq: u64, cx: &mut Context<Tasks>) -> Option<view::Embed> {
    Some(embedded(view, Some(seq), &Given::a_cards_message(), cx)?.flows())
}

pub(crate) fn frame(
    view: &Tasks,
    keeps: f32,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let head = view.open.head();
    let end = head.map(|task| crate::turns::at_the_end(view, task));
    let given = Given {
        // also before the task is read: who stands there decides where the first words do
        at_the_end: Some(end.unwrap_or_default()),
        ..with_its_rows(view)
    };
    let Some(frame) = embedded(view, view.landing_at(), &given, cx) else {
        let talk = design::coming("task-talk-reading", READING, &look.ladder, &look.theme);
        let talk = talk.rows(design::Lead::Face, design::placeholder::PAGE);
        return talk.build().into_any_element();
    };
    let frame = frame.shares_layer().flex_1();
    fitted(frame, move |size, style| style.min_h(size.height * keeps)).into_any_element()
}
