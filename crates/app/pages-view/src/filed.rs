//! A page's address in the workspace, which says what page sits under which, and a page moved by
//! filing it there: drawn where it was let go until the workspace answers and is read again. A drop
//! never takes a page out of a Personal Workspace, which the workspace itself refuses.
use std::collections::BTreeSet;

use hierarchy_contract::{Child, Filing, Parent, Spot};
use pages_contract::PageId;
use view::host::Ended;
use view::prelude::*;

use crate::places::{LevelAt, Listed};
use crate::tree::{Beside, Destination, Found};
use crate::{Cx, Pages, words};

/// A page let go in the tree, drawn where it was let go until its op is answered and the levels it
/// left and joined have been read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Moved {
    row: Listed,
    joined: LevelAt,
    beside: Beside,
    unread: BTreeSet<LevelAt>,
    applied: bool,
}

impl Moved {
    fn spot_among(&self, rows: &[&Listed]) -> usize {
        let is_under_a_page = matches!(self.joined, LevelAt::Under(_));
        if !is_under_a_page {
            return rows.partition_point(|row| row.page < self.row.page);
        }
        let stands = |page| rows.iter().position(|row| row.page == page);
        let spot = match self.beside {
            Beside::Before(next) => stands(next),
            Beside::After(last) => stands(last).map(|last| last + 1),
            Beside::Last => None,
        };
        spot.unwrap_or(rows.len())
    }
}

/// The address the workspace files a page under.
pub(crate) fn address(page: PageId) -> Option<String> {
    ducklink::path(pages_contract::PROGRAM, &[&page.to_string()])
}

pub(crate) fn page_of(address: &str) -> Option<PageId> {
    let tail = address.strip_prefix(&ducklink::path(pages_contract::PROGRAM, &[])?)?;
    tail.strip_prefix('/')?.parse().ok()
}

impl Pages {
    pub(crate) fn file_at(&mut self, mine: bool, row: &Found, to: Destination, cx: Cx) {
        let Some(moved) = address(row.page) else {
            return;
        };
        let op = match to.parent.and_then(address) {
            Some(above) => {
                let entry = |page| address(page).map(Child::Entry);
                let spot = match to.beside {
                    Beside::Before(page) => entry(page).map(Spot::Before),
                    Beside::After(page) => entry(page).map(Spot::After),
                    Beside::Last => Some(Spot::Last),
                };
                let Some(spot) = spot else {
                    return;
                };
                let filing = Filing {
                    address: moved,
                    parent: Parent::Entry(above),
                    spot,
                };
                hierarchy_contract::Op::FileKept {
                    filings: vec![filing],
                }
            }
            None => hierarchy_contract::Op::UnfileKept {
                addresses: vec![moved],
            },
        };
        if let Some(parent) = to.parent {
            self.unfolded.insert(parent);
        }
        let moved = self.stands_at(mine, row, to);
        self.send_filing(op, moved, cx);
        cx.notify();
    }

    fn stands_at(&mut self, mine: bool, row: &Found, to: Destination) -> Moved {
        let left = LevelAt::of(mine, row.parent);
        let joined = LevelAt::of(mine, to.parent);
        let mut unread = BTreeSet::from([left, joined]);
        let before = self
            .moved
            .iter()
            .position(|moved| moved.row.page == row.page);
        if let Some(before) = before {
            unread.extend(self.moved.remove(before).unread);
        }
        let moved = Moved {
            row: Listed {
                page: row.page,
                title: row.title.clone(),
                holds: row.has_children,
            },
            joined,
            beside: to.beside,
            unread,
            applied: false,
        };
        self.moved.push(moved.clone());
        moved
    }

    pub(crate) fn rows_at(&self, at: LevelAt) -> Vec<&Listed> {
        let read = self.places.level(at).map(|level| level.rows());
        let mut rows: Vec<&Listed> = read.unwrap_or_default().iter().collect();
        for moved in &self.moved {
            rows.retain(|row| row.page != moved.row.page);
            if moved.joined == at {
                rows.insert(moved.spot_among(&rows), &moved.row);
            }
        }
        rows
    }

    fn move_answered(&mut self, sent: &Moved, applied: bool, cx: Cx) {
        let Some(at) = self.moved.iter().position(|moved| moved == sent) else {
            return;
        };
        if !applied {
            self.moved.remove(at);
            return;
        }
        self.moved[at].applied = true;
        for at in sent.unread.iter().copied() {
            if let Some(level) = self.places.level_mut(at) {
                level.read_anew(move |view, cx| view.level_read(at, cx), cx);
            }
        }
        self.moves_read();
    }

    fn level_read(&mut self, at: LevelAt, cx: Cx) {
        for moved in self.moved.iter_mut().filter(|moved| moved.applied) {
            moved.unread.remove(&at);
        }
        self.moves_read();
        cx.notify();
    }

    pub(crate) fn moves_read(&mut self) {
        let places = &self.places;
        self.moved.retain_mut(|moved| {
            if moved.applied {
                moved.unread.retain(|at| places.level(*at).is_some());
            }
            !moved.applied | !moved.unread.is_empty()
        });
    }

    fn by_title(&self, said: &str) -> String {
        let named = |word: &str| {
            let title = page_of(word).and_then(|page| self.places.title_of(page));
            match title {
                Some(title) => format!("“{}”", words::shown_title(title)),
                None => word.to_owned(),
            }
        };
        let said: Vec<String> = said.split(' ').map(named).collect();
        said.join(" ")
    }

    fn send_filing(&mut self, op: hierarchy_contract::Op, moved: Moved, cx: Cx) {
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<hierarchy_contract::Contract>>(op).await;
            host.ended(hierarchy_contract::PROGRAM, answer).await
        };
        cx.hear(sent, move |view, ended, cx| {
            let is_moved = matches!(ended, Ended::Applied(_));
            view.move_answered(&moved, is_moved, cx);
            let refused = words::not_done(&ended).map(|said| view.by_title(&said));
            view.note = refused.or(view.note.take());
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pages_address_reads_back_as_the_page() {
        let written = address(7).unwrap();
        assert_eq!(written, "@ducktape-industries/pages/7");
        assert_eq!(page_of(&written), Some(7));
        assert_eq!(page_of("chat/general"), None);
    }
}
