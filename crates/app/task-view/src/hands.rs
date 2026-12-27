//! Who is at each task now: every conversation of an agent at work whose thing is a task, as Now counts
//! them, and the card that holds the tool in its hand. A step an agent takes moves it, so a row asks for
//! the hands at its own task and is drawn again alone.
use std::collections::BTreeMap;

use identity_contract::Look;
use view::Div;
use view::faces::{Faces, Picture, Wearer, Worn};
use view::prelude::*;
use working_view::{AtWork, lists};

use crate::told::change_of;
use crate::waits::Place;
use crate::words::task_linked;
use crate::{Wait, Word};

/// One conversation at a task: whose it is, and what it does there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AtIt {
    pub(crate) agent: u64,
    pub(crate) icon: String,
    pub(crate) does: String,
}

#[derive(Default)]
pub(crate) struct Hands(BTreeMap<u32, Vec<AtIt>>);

impl Hands {
    pub(crate) fn of(at_work: &Entity<AtWork>, cx: &mut Context<Self>) -> Self {
        let moved = |hands: &mut Self, at_work: Entity<AtWork>, cx: &mut Context<Self>| {
            hands.stand(at_each_task(&at_work.get()), cx);
        };
        cx.observe(at_work, moved).detach();
        Self::default()
    }

    fn stand(&mut self, hands: BTreeMap<u32, Vec<AtIt>>, cx: &mut Context<Self>) {
        if self.0 != hands {
            self.0 = hands;
            cx.notify();
        }
    }

    pub(crate) fn at(&self, task: u32) -> &[AtIt] {
        self.0.get(&task).map_or(&[], Vec::as_slice)
    }
}

fn at_each_task(at_work: &AtWork) -> BTreeMap<u32, Vec<AtIt>> {
    let chain = at_work.chain();
    let mut hands: BTreeMap<u32, Vec<AtIt>> = BTreeMap::new();
    for busy in at_work.busy().into_iter().flatten() {
        for work in &busy.works {
            let link = work.link.as_deref();
            let Some(task) = link.and_then(|link| task_linked(link, chain)) else {
                continue;
            };
            let doing = at_work.doing(work.conversation);
            hands.entry(task).or_default().push(AtIt {
                agent: busy.agent,
                icon: doing.drawn_as().to_owned(),
                does: doing.act(),
            });
        }
    }
    hands
}

pub(crate) fn at_a_wait(
    at_work: &AtWork,
    owner: Option<u64>,
    wait: &Wait,
    place: &Place,
) -> Vec<AtIt> {
    let chain = at_work.chain();
    let change = change_of(&wait.link, chain);
    let is_there = |link: &str| {
        let is_the_change = change.is_some() && change_of(link, chain) == change;
        link == wait.link || is_the_change
    };
    let mut there = Vec::new();
    for busy in at_work.busy().into_iter().flatten() {
        let is_awaited = wait.awaited == Some(busy.agent);
        let may_answer = is_awaited || wait.awaited.is_none();
        let counts = may_answer && owner != Some(busy.agent);
        if !counts {
            continue;
        }
        let works = busy.works.iter();
        let works = works.filter(|work| work.link.as_deref().is_some_and(is_there));
        there.extend(works.map(|work| AtIt {
            agent: busy.agent,
            icon: at_work.doing(work.conversation).drawn_as().to_owned(),
            does: match is_awaited && change.is_some() {
                true => says!(
                    format!("Reviewing {}", place.called),
                    format!("{} 검토 중", place.called)
                ),
                false => says!(
                    format!("Working {}", place.said()),
                    format!("{} 작업 중", place.said())
                ),
            },
        }));
    }
    there
}

pub(crate) fn says(hands: &[AtIt]) -> Option<String> {
    let (first, others) = hands.split_first()?;
    Some(match others.len() {
        0 => first.does.clone(),
        more => says!(
            format!("{}, and {more} more", first.does),
            format!("{} 외 {more}건", first.does)
        ),
    })
}

pub(crate) fn at_the_face(hands: &[AtIt], theme: &Theme) -> Div {
    let icons: Vec<&str> = hands.iter().map(|at| at.icon.as_str()).collect();
    lists::at_the_face(&icons, theme)
}

/// An account's face with the pictures of it at work and glad, of which `wears` takes one.
pub(crate) fn worn(faces: &Faces, account: u64) -> Worn {
    faces.stirring(account, Some(design::Stirs::AtWork { called: false }))
}

pub(crate) fn wears(worn: &Worn, status: Word, hands: &[AtIt]) -> Wearer {
    let look = match (status, hands.is_empty()) {
        (Word::Done, _) => Some(Look::Glad),
        (_, false) => Some(Look::Working),
        (_, true) => None,
    };
    let wearer = worn.wearer.clone();
    match look.and_then(|look| worn.looks.of(look)) {
        Some(kept) => Wearer {
            picture: Picture::Drawn(kept),
            ..wearer
        },
        None => wearer,
    }
}
