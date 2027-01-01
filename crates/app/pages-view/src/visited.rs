//! Where the reader stood at each visit to a page (`view::VisitNumber`), a link that lands in the page
//! shown being one of its own: the line at its top and what was open beside it, kept as the visit is
//! left and stood at again as the window's history returns to it. Under a finger that history has a
//! page once, and returns to the visit it was left in.
use pages_contract::{BlockId, PageId};
use view::prelude::*;

use crate::edit::Landing;
use crate::page_lines::Top;
use crate::{Pages, Side};

/// One visit to a page, as its place in the window's history names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Visit {
    pub(crate) page: PageId,
    pub(crate) number: u64,
}

impl Visit {
    pub(crate) fn stands(self) -> view::Stands {
        view::Stands::visit(1, self.page.to_string(), self.place())
    }

    pub(crate) fn place(self) -> Vec<u8> {
        format!("{} {}", self.page, self.number).into_bytes()
    }

    pub(crate) fn at(place: &[u8]) -> Option<Self> {
        let place = std::str::from_utf8(place).ok()?;
        let named_before_numbers = (place, "0");
        let (page, number) = place.split_once(' ').unwrap_or(named_before_numbers);
        let (page, number) = (page.parse().ok()?, number.parse().ok()?);
        Some(Self { page, number })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Visited {
    top: Option<Top>,
    side: Side,
    comments: Option<BlockId>,
}

impl Pages {
    pub(crate) fn begin_visit(&mut self, page: PageId, landing: Option<Landing>) {
        if self.doc.is_some() {
            let left = Visited {
                top: self.open_page.listed.top(),
                side: self.side,
                comments: self.open_page.talk.open,
            };
            self.visited.insert(self.visit.shown(), left);
        }
        let here = self.kept == Some(page);
        match landing {
            Some(Landing {
                returned: Some(visit),
                ..
            }) => {
                self.visits.returned();
                self.visit.returned(visit);
            }
            Some(Landing {
                target,
                returned: None,
            }) => {
                self.visits.routed();
                self.visit
                    .opens(here, target.landing_within_its_page().as_deref());
            }
            None => self.visit.opens(here, None),
        }
    }

    pub(crate) fn land_at(&mut self, landing: Landing, cx: &mut Context<Self>) {
        self.arrive(landing.target, cx);
        let visited = (landing.returned).and_then(|visit| self.visited.get(&visit).copied());
        let Some(visited) = visited else {
            return;
        };
        self.open_page.talk.open = visited.comments;
        self.open_page.sight.rests();
        self.side = visited.side;
        if self.side == Side::History {
            self.open_history(cx);
        }
        if let Some(top) = visited.top {
            self.open_page.listed.stand_at(top);
        }
    }
}
