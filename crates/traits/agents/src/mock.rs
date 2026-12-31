//! For the tests of a view that asks the trait: what a network's agents are at, said in a few rows, and
//! the trait's answers from them.
use abi::AccountNumber;
use abi::open::Open;
use resource_trait::Address;
use store::{PageRequest, PageRows};

use crate::{ActivityState, Followed, Now, Query, Reply, Turn, Which, Work};

/// An agent at work at a place, and what it does there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub conversation: u64,
    pub agent: AccountNumber,
    pub at: Address,
    pub state: ActivityState,
}

impl Mark {
    pub fn work(&self) -> Work {
        self.of(Work::of(self.agent, self.conversation))
    }

    fn of(&self, work: Work) -> Work {
        Work {
            conversation: self.conversation,
            agent: self.agent,
            at: Some(self.at.clone()),
            is_held: self.state == ActivityState::Held,
            ..work
        }
    }

    fn tells(&self, now: &mut Now) {
        let writes_here = self.state == ActivityState::Answering;
        now.does = Some(self.state);
        now.writes_at = writes_here.then(|| self.at.clone());
    }
}

/// One whose turn called `tools` tools, the last of which does `latest`.
pub fn turned(conversation: u64, tools: u64, latest: &str) -> Now {
    Now {
        turn: Some(Turn {
            tools,
            latest: latest.to_owned(),
            kind: None,
            icon: None,
            is_on_its_way: false,
            computer: None,
        }),
        ..Now::of(conversation, ActivityState::Tools)
    }
}

/// What the agents of a network are at.
#[derive(Clone, Debug, Default)]
pub struct Agents {
    pub marks: Vec<Mark>,
    /// What is told of a conversation beside its mark, and those with none.
    pub works: Vec<Work>,
    /// Which of those stands at what a link names.
    pub linked: Vec<(String, u64)>,
    /// What each does now, beside what its mark says. One not named here asks its model.
    pub now: Vec<Now>,
}

impl Agents {
    /// None for whom may be asked and what was done, which a test answers by itself.
    pub fn answer(&self, asked: &Query) -> Option<Reply> {
        match asked {
            Query::At { which, page } => Some(Reply::At(paged(self.at(which), page))),
            Query::Now { of } => {
                let now = of.iter().filter_map(|one| self.does(one));
                Some(Reply::Now(now.map(|now| Open::of(&now)).collect()))
            }
            Query::Askable { .. } | Query::Told { .. } | Query::SealedTalk { .. } => None,
        }
    }

    fn at(&self, which: &Which) -> Vec<Work> {
        let at_places = |is_asked: &dyn Fn(&Address) -> bool| -> Vec<Work> {
            let marks = self.marks.iter().filter(|mark| is_asked(&mark.at));
            marks.map(|mark| mark.of(self.told(mark))).collect()
        };
        let those = |is_asked: &dyn Fn(&Work) -> bool| -> Vec<Work> {
            let works = self.conversations().into_iter();
            works.filter(|work| is_asked(work)).collect()
        };
        match which {
            Which::AtWork => those(&|work| work.is_at_work),
            Which::At(place) => at_places(&|at| {
                at.resource == place.resource && at.anchor.starts_with(&place.anchor)
            }),
            Which::PartsOf(resource) => {
                at_places(&|at| at.resource == *resource && !at.anchor.is_empty())
            }
            Which::Link(link) => those(&|work| {
                let mut linked = self.linked.iter();
                linked.any(|(at, conversation)| at == link && *conversation == work.conversation)
            }),
            Which::These(these) => those(&|work| these.contains(&work.conversation)),
            Which::Of(agent) => those(&|work| work.agent == *agent),
            Which::Wrote(messages) => those(&|work| {
                let mut wrote = work.wrote.iter();
                wrote.any(|wrote| messages.contains(&wrote.message))
            }),
        }
    }

    /// Every conversation told of, each once, at no place.
    fn conversations(&self) -> Vec<Work> {
        let mut told = self.works.clone();
        let answers = |mark: &&Mark| mark.state != ActivityState::Held;
        for mark in self.marks.iter().filter(answers) {
            if told
                .iter()
                .all(|work| work.conversation != mark.conversation)
            {
                told.push(Work::of(mark.agent, mark.conversation));
            }
        }
        told
    }

    fn told(&self, mark: &Mark) -> Work {
        let mut works = self.works.iter();
        let told = works.find(|work| work.conversation == mark.conversation);
        told.cloned().unwrap_or_else(|| mark.work())
    }

    fn does(&self, of: &Followed) -> Option<Now> {
        let id = of.conversation;
        let mut marks = self.marks.iter().filter(|mark| mark.conversation == id);
        let said = self.now.iter().find(|now| now.conversation == id);
        let work = self.works.iter().find(|work| work.conversation == id);
        let is_known = marks.clone().next().is_some() || said.is_some() || work.is_some();
        let mut now = said
            .cloned()
            .unwrap_or_else(|| Now::of(id, ActivityState::Preparing));
        if work.is_some_and(|work| !work.is_at_work) {
            now.does = None;
        }
        if let Some(mark) = marks.find(|mark| mark.state != ActivityState::Held) {
            mark.tells(&mut now);
        }
        if !of.hears {
            now.feed = None;
        }
        if of.shows.is_none() {
            now.draft = None;
            now.fates = Vec::new();
        }
        is_known.then_some(now)
    }
}

fn paged(works: Vec<Work>, page: &PageRequest) -> PageRows<Open<Work>> {
    let limit = page.limit.unwrap_or(works.len() as u64) as usize;
    PageRows {
        next: (works.len() > limit).then(Vec::new),
        items: works.iter().take(limit).map(Open::of).collect(),
    }
}
