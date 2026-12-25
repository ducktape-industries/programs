//! Who is at each task now: every conversation of an agent at work whose thing is a task, as Now counts
//! them, and the card that holds the tool in its hand.
use std::collections::BTreeMap;
use std::rc::Rc;

use identity_contract::Look;
use view::Div;
use view::faces::{Faces, Picture, Wearer};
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

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hands(Rc<BTreeMap<u32, Vec<AtIt>>>);

impl Hands {
    pub(crate) fn of(at_work: &AtWork, chain: &str) -> Self {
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
        Self(Rc::new(hands))
    }

    pub(crate) fn at(&self, task: u32) -> &[AtIt] {
        self.0.get(&task).map_or(&[], Vec::as_slice)
    }
}

pub(crate) fn at_a_wait(
    at_work: &AtWork,
    chain: &str,
    owner: Option<u64>,
    wait: &Wait,
    place: &Place,
) -> Vec<AtIt> {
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
                true => format!("Reviewing {}", place.called),
                false => format!("Working {}", place.said()),
            },
        }));
    }
    there
}

pub(crate) fn says(hands: &[AtIt]) -> Option<String> {
    let (first, others) = hands.split_first()?;
    Some(match others.len() {
        0 => first.does.clone(),
        more => format!("{}, and {more} more", first.does),
    })
}

pub(crate) fn at_the_face(hands: &[AtIt], theme: &Theme) -> Div {
    let icons: Vec<&str> = hands.iter().map(|at| at.icon.as_str()).collect();
    lists::at_the_face(&icons, theme)
}

pub(crate) fn look(status: Word, hands: &[AtIt]) -> Option<Look> {
    match (status, hands.is_empty()) {
        (Word::Done, _) => Some(Look::Glad),
        (_, false) => Some(Look::Working),
        (_, true) => None,
    }
}

pub(crate) fn worn(faces: &Faces, account: u64, look: Option<Look>) -> Wearer {
    let wearer = faces.of(account);
    let kept = look.and_then(|look| {
        let stirs = design::Stirs::AtWork { called: false };
        faces.stirring(account, Some(stirs)).looks.of(look)
    });
    match kept {
        Some(kept) => Wearer {
            picture: Picture::Drawn(kept),
            ..wearer
        },
        None => wearer,
    }
}
