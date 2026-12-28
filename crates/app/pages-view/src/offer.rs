//! What a page nobody has written in offers under its title: jobs to ask an agent for. A press says
//! the job on the page as the reader's own comment and the agent named in it goes on from there, so
//! nothing of it is kept but that comment.
use conversations_contract::{Access, Posting, Readers};
use harness_contract::{AskableAgent, PageRequest};
use pages_contract::PageId;
use view::host::Ended;
use view::prelude::*;

use crate::block::Kind;
use crate::discussion::Talk;
use crate::doc::Doc;
use crate::{Cx, Pages, Side, store, words};

/// A page an agent could keep, and what the reader's comment asks for it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Job {
    pub(crate) id: &'static str,
    pub(crate) name: Words,
    asks: Words,
}

pub(crate) static JOBS: [Job; 5] = [
    Job {
        id: "morning",
        name: Words::new("Morning board", "아침 브리핑"),
        asks: Words::new(
            "Keep this page as my morning board. At the top, what waits on me and what was \
               finished for me, as lists that read the network live, so they are right whenever I \
               open the page. Under them, the few things that need me today, which you write again \
               each morning. Ask me here what to watch if you can't tell.",
            "매일 아침 이 페이지에서 오늘 할 일을 한눈에 보고 싶어요. 맨 위에는 제 차례가 된 일과 저를 위해 마무리해 준 일을 목록으로 나눠 보여 주세요. 언제 열어도 최신 내용이 보이도록 두 목록은 네트워크에서 실시간으로 불러와 주세요. 그 아래에는 오늘 제가 꼭 챙길 일만 몇 가지 골라 매일 아침 새로 써 주세요. 뭘 살펴봐야 할지 모르겠으면 여기서 저한테 물어봐 주세요.",
        ),
    },
    Job {
        id: "release",
        name: Words::new("Release prep", "릴리스 준비"),
        asks: Words::new(
            "Keep this page as the board for our next release: what is left to do, who has it \
               and what is stuck, as lists that read the network live where they can, then a \
               checklist I can tick and a draft of the release notes. Keep it current as work \
               lands. Ask me here which release it is.",
            "다음 릴리스 준비 상황을 이 페이지에 정리해 주세요. 어떤 릴리스인지는 여기서 저한테 먼저 물어봐 주세요. 어떤 일이 남았고 누가 맡았는지, 어디서 막혔는지 목록으로 보여 주세요. 가능한 항목은 네트워크에서 실시간으로 불러와 주세요. 그 아래에는 제가 직접 완료 표시를 할 수 있는 체크리스트와 릴리스 노트 초안을 넣어 주세요. 작업이 반영될 때마다 페이지도 업데이트해 주세요.",
        ),
    },
    Job {
        id: "inbox",
        name: Words::new("Customer inbox", "고객 문의함"),
        asks: Words::new(
            "Keep this page as our customer inbox: what customers ask and report, each with who \
               said it, where, and what became of it, the unanswered ones first. Ask me here where \
               our customers write to us.",
            "이 페이지를 우리 팀의 고객 문의함으로 쓰고 싶어요. 고객들이 어디로 연락하는지 여기서 저한테 먼저 물어봐 주세요. 고객 문의와 제보를 여기에 계속 모아 주세요. 누가 어디서 어떤 내용을 보냈고 어떻게 처리됐는지 한 건씩 적어 주세요. 아직 답하지 않은 건 맨 위에 보여 주세요.",
        ),
    },
    Job {
        id: "review",
        name: Words::new("Weekly review", "주간 회고"),
        asks: Words::new(
            "Keep this page as our weekly review. Each week, add a section at the top: what we \
               finished, what slipped and why, what we learned and what comes next. Ask me here \
               which day suits us and whose work it covers.",
            "이 페이지에 우리 팀의 주간 회고를 쌓아 가고 싶어요. 어느 요일이 좋을지, 누구의 일을 다룰지 여기서 저한테 먼저 물어봐 주세요. 매주 페이지 맨 위에 새 섹션을 만들어 이번 주에 끝낸 일, 미뤄진 일과 그 이유, 배운 점, 다음에 할 일을 적어 주세요.",
        ),
    },
    Job {
        id: "research",
        name: Words::new("Research notes", "조사 노트"),
        asks: Words::new(
            "Keep this page as notes on one subject: what we know with its sources, what is \
               still open, and what changed since the last time you looked, newest first. Ask me \
               here what to look into.",
            "한 가지 주제를 계속 살펴보면서 이 페이지에 조사한 내용을 정리해 주세요. 어떤 주제인지는 여기서 저한테 먼저 물어봐 주세요. 지금까지 알아낸 내용과 그 출처, 아직 답을 못 찾은 질문, 지난번에 확인한 뒤로 달라진 점을 적어 주세요. 새 내용이 맨 위에 오게 해 주세요.",
        ),
    },
];

/// Whom the page offers to ask, and the job on its way to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offered {
    pub(crate) agent: AskableAgent,
    pub(crate) sent: Option<&'static str>,
}

#[derive(Default)]
pub(crate) struct Offer {
    first_askable: Reread<Option<AskableAgent>>,
    is_asked_in_words: bool,
}

fn is_blank(doc: &Doc) -> bool {
    let mut lines = doc.rows.iter().skip(1).map(|line| &line.block);
    lines.all(|line| (line.kind == Kind::Paragraph) & line.inline.text.is_empty())
}

fn is_unsaid(talk: &Talk) -> bool {
    let parts = talk.parts.ready();
    let is_no_block_spoken_on = parts.is_some_and(|parts| parts.iter().all(|part| part.count == 0));
    is_no_block_spoken_on & (talk.is_page_spoken_on.ready() == Some(&false))
}

fn lets_anyone_in(access: &Access) -> bool {
    (access.readers == Readers::Anyone) & (access.posting == Posting::Anyone)
}

impl Pages {
    fn is_untouched(&self) -> bool {
        self.doc.as_ref().is_some_and(is_blank) & is_unsaid(&self.open_page.talk)
    }

    pub(crate) fn settle_offer(&mut self, cx: Cx) {
        let Some((page, account)) = self.shown_page().zip(self.me) else {
            return;
        };
        let is_heard = self.open_page.talk.is_page_spoken_on.ready() == Some(&true);
        if is_heard {
            self.goes_on_in_discussion(page, cx);
        }
        if !self.is_untouched() {
            return;
        }
        cx.stand(
            self,
            |view| &mut view.open_page.offer.first_askable,
            harness_contract::ask::Askable {
                account,
                page: PageRequest::first(1),
            },
            |askable| askable.items.into_iter().next(),
            |_, _| {},
        );
    }

    fn goes_on_in_discussion(&mut self, page: PageId, cx: Cx) {
        if self.jobs_sent.remove(&page).is_some() {
            self.side = Side::Discussion;
            cx.notify();
        }
    }

    pub(crate) fn offered(&self) -> Option<Offered> {
        let page = self.shown_page()?;
        let offer = &self.open_page.offer;
        let access = self.open_page.access.ready()?.as_ref()?;
        let agent = offer.first_askable.ready()?.clone()?;
        (lets_anyone_in(access) & self.is_untouched()).then_some(Offered {
            agent,
            sent: self.jobs_sent.get(&page).copied(),
        })
    }

    pub(crate) fn asked_in_words(&self) -> Option<AskableAgent> {
        let offered = self.offered()?;
        self.open_page
            .offer
            .is_asked_in_words
            .then_some(offered.agent)
    }

    pub(crate) fn ask_in_words(&mut self, cx: Cx) {
        self.open_page.offer.is_asked_in_words = true;
        self.side = Side::Discussion;
        cx.notify();
    }

    pub(crate) fn asks_in_words_no_more(&mut self) {
        self.open_page.offer.is_asked_in_words = false;
    }

    pub(crate) fn ask_for(&mut self, job: &'static Job, cx: Cx) {
        let free = self.offered().filter(|offered| offered.sent.is_none());
        let Some((offered, page)) = free.zip(self.shown_page()) else {
            return;
        };
        self.jobs_sent.insert(page, job.id);
        let host = cx.host();
        let said = format!("<@{}> {}", offered.agent.agent, job.asks);
        let posted = async move {
            let answer = store::say(host.clone(), page, said).await;
            host.ended(conversations_contract::PROGRAM, answer).await
        };
        cx.see_out(posted, move |view, ended, cx| view.asked(page, &ended, cx));
        cx.notify();
    }

    fn asked(&mut self, page: PageId, ended: &Ended, cx: Cx) {
        let is_here = self.shown_page() == Some(page);
        match words::not_done(ended) {
            Some(why) => {
                self.note = Some(why);
                self.jobs_sent.remove(&page);
            }
            None if is_here => {}
            None => {
                self.jobs_sent.remove(&page);
            }
        }
        cx.notify();
    }
}
