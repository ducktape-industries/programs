//! Which page sits under which, as the workspace files them: one `Where` over the listed pages'
//! addresses names each one's parent, and a `Level` under each unfolded page with pages under it
//! gives their order. A sub-page is moved by filing it there.
use std::collections::BTreeSet;

use hierarchy_contract::{Child, Filing, Parent, Placed, Spot};
use pages_contract::PageId;
use view::design;
use view::methods::Submitted;
use view::prelude::*;

use crate::tree::Destination;
use crate::{Cx, Pages, words};

pub(crate) type Placings = Vec<(String, Option<Parent>)>;

/// What says where the pages are: the one read of which page each is under, and the order under one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Read {
    Under,
    Order(PageId),
}

/// A page let go in the tree, drawn where it was let go until its op is answered and what says where
/// it went has been read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Moved {
    page: PageId,
    to: Destination,
    unread: Option<BTreeSet<Read>>,
}

/// The address the workspace files a page under.
pub(crate) fn address(page: PageId) -> Option<String> {
    ducklink::path(pages_contract::PROGRAM, &[&page.to_string()])
}

fn page_of(address: &str) -> Option<PageId> {
    let tail = address.strip_prefix(&ducklink::path(pages_contract::PROGRAM, &[])?)?;
    tail.strip_prefix('/')?.parse().ok()
}

impl Pages {
    pub(crate) fn parent_of(&self, page: PageId) -> Option<PageId> {
        match self.moved.iter().find(|moved| moved.page == page) {
            Some(moved) => moved.to.parent,
            None => self.read_parent_of(page),
        }
    }

    fn read_parent_of(&self, page: PageId) -> Option<PageId> {
        let address = address(page)?;
        let placings = self.filed.ready()?;
        let (_, parent) = placings.iter().find(|(filed, _)| *filed == address)?;
        match parent {
            Some(Parent::Entry(above)) => page_of(above),
            _ => None,
        }
    }

    pub(crate) fn order_of(&self, page: PageId) -> Option<Vec<PageId>> {
        let mut order = self.orders.get(&page)?.ready()?.clone();
        for moved in self
            .moved
            .iter()
            .filter(|moved| moved.to.parent == Some(page))
        {
            order.retain(|other| *other != moved.page);
            let after = moved.to.after;
            let above = after.and_then(|after| order.iter().position(|other| *other == after));
            order.insert(above.map_or(0, |above| above + 1), moved.page);
        }
        Some(order)
    }

    fn moves(&mut self, page: PageId, to: Destination, cx: Cx) -> Moved {
        let moved = Moved {
            page,
            to,
            unread: None,
        };
        self.moved.retain(|other| other.page != page);
        self.moved.push(moved.clone());
        self.tree_moved(cx);
        moved
    }

    fn move_answered(&mut self, sent: &Moved, applied: bool, cx: Cx) {
        let Some(at) = self.moved.iter().position(|moved| moved == sent) else {
            return;
        };
        if !applied {
            self.moved.remove(at);
            return;
        }
        self.filed.ask_anew();
        let mut touched = BTreeSet::from([Read::Under]);
        if let Some(parent) = sent.to.parent {
            touched.insert(Read::Order(parent));
            if let Some(order) = self.orders.get_mut(&parent) {
                order.ask_anew();
            }
        }
        self.moved[at].unread = Some(touched);
        self.settle_filed(cx);
    }

    fn read_landed(&mut self, read: Read, cx: Cx) {
        let is_read = match read {
            Read::Under => self.filed.ready().is_some() & self.filed.refused().is_none(),
            Read::Order(page) => (self.orders.get(&page))
                .is_some_and(|order| order.ready().is_some() & order.refused().is_none()),
        };
        if is_read {
            for unread in self
                .moved
                .iter_mut()
                .filter_map(|moved| moved.unread.as_mut())
            {
                unread.remove(&read);
            }
        }
        self.tree_moved(cx);
    }

    pub(crate) fn moves_read(&mut self) {
        let orders = &self.orders;
        let stands = |read: &Read| match read {
            Read::Under => true,
            Read::Order(page) => orders.contains_key(page),
        };
        self.moved.retain(|moved| {
            let unread = moved.unread.as_ref();
            unread.is_none_or(|unread| unread.iter().any(stands))
        });
    }

    fn listed_pages(&self) -> Vec<PageId> {
        [&self.places.shared, &self.places.home]
            .into_iter()
            .filter_map(|place| place.ready())
            .flat_map(|titled| titled.iter().map(|titled| titled.page))
            .collect()
    }

    fn filed_ask(&self) -> Option<hierarchy_contract::ask::Where> {
        let addresses: Vec<String> = self
            .listed_pages()
            .into_iter()
            .filter_map(address)
            .collect();
        (!addresses.is_empty()).then_some(hierarchy_contract::ask::Where { addresses })
    }

    pub(crate) fn settle_filed(&mut self, cx: Cx) {
        let Some(ask) = self.filed_ask() else {
            self.filed = Reread::default();
            return;
        };
        cx.stand(
            self,
            |view| &mut view.filed,
            ask,
            |placings| placings,
            |view, cx| view.read_landed(Read::Under, cx),
        );
    }

    pub(crate) fn settle_orders(&mut self, cx: Cx) {
        let holding: BTreeSet<PageId> = (self.listed_pages().into_iter())
            .filter_map(|page| self.parent_of(page))
            .collect();
        let wanted: BTreeSet<PageId> = holding.intersection(&self.unfolded).copied().collect();
        self.orders.retain(|page, _| wanted.contains(page));
        for page in wanted {
            let Some(ask) = level_ask(page) else {
                continue;
            };
            cx.stand(
                self,
                move |view| view.orders.entry(page).or_default(),
                ask,
                ordered,
                move |view, cx| view.read_landed(Read::Order(page), cx),
            );
        }
    }

    /// `page` put where `to` says: under a page, filed there after the page `to` names, else first;
    /// at the top, taken out from under the page it was under.
    pub(crate) fn file_at(&mut self, page: PageId, to: Destination, cx: Cx) {
        let Some(moved) = address(page) else {
            return;
        };
        let op = match to.parent.and_then(address) {
            Some(above) => {
                let spot = match to.after.and_then(address) {
                    Some(after) => Spot::After(Child::Entry(after)),
                    None => Spot::First,
                };
                let filing = Filing {
                    address: moved,
                    parent: Parent::Entry(above),
                    spot,
                };
                hierarchy_contract::Op::File {
                    filings: vec![filing],
                }
            }
            None => hierarchy_contract::Op::Unfile {
                addresses: vec![moved],
            },
        };
        if let Some(parent) = to.parent {
            self.unfolded.insert(parent);
        }
        let moved = self.moves(page, to, cx);
        self.send_filing(op, moved, cx);
    }

    fn send_filing(&mut self, op: hierarchy_contract::Op, moved: Moved, cx: Cx) {
        let host = cx.host();
        let sent = async move { host.ask::<Submit<hierarchy_contract::Contract>>(op).await };
        cx.land(sent, move |view, sent, cx| {
            let note = match sent {
                Ok(Submitted::Applied { .. }) => None,
                Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                    Some(design::sentence(&refusal))
                }
                Ok(Submitted::InDoubt { .. }) => Some(words::MOVE_IN_DOUBT.into()),
            };
            view.move_answered(&moved, note.is_none(), cx);
            view.note = note.or(view.note.take());
            view.tree_moved(cx);
            cx.notify();
        })
        .detach();
    }
}

fn level_ask(page: PageId) -> Option<hierarchy_contract::ask::Level> {
    Some(hierarchy_contract::ask::Level {
        parent: Parent::Entry(address(page)?),
        page: hierarchy_contract::PageRequest {
            after: None,
            limit: None,
        },
    })
}

fn ordered(level: hierarchy_contract::PageResponse<Placed>) -> Vec<PageId> {
    (level.items.iter())
        .filter_map(|placed| match placed {
            Placed::Entry(entry) => page_of(&entry.address),
            Placed::Folder(_) => None,
        })
        .collect()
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
