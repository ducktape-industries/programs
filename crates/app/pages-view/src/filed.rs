//! Which page sits under which, as the workspace files them: one standing `Where` over the listed
//! pages' addresses names each one's parent, and a standing `Level` under each unfolded page with
//! pages under it gives their order. A sub-page is made and moved by filing it there.
use std::collections::BTreeSet;

use hierarchy::{Child, Filing, Parent, Placed, Spot};
use pages::PageId;
use view::design;
use view::methods::Submitted;
use view::prelude::*;

use crate::tree::Destination;
use crate::{Cx, Pages, words};

pub(crate) type Placings = Vec<(String, Option<Parent>)>;

/// The address the workspace files a page under.
pub(crate) fn address(page: PageId) -> Option<String> {
    ducklink::path(pages::PROGRAM, &[&page.to_string()])
}

fn page_of(address: &str) -> Option<PageId> {
    let tail = address.strip_prefix(&ducklink::path(pages::PROGRAM, &[])?)?;
    tail.strip_prefix('/')?.parse().ok()
}

impl Pages {
    /// The page the workspace files `page` under, once read.
    pub(crate) fn parent_of(&self, page: PageId) -> Option<PageId> {
        let address = address(page)?;
        let placings = self.filed.ready()?;
        let (_, parent) = placings.iter().find(|(filed, _)| *filed == address)?;
        match parent {
            Some(Parent::Entry(above)) => page_of(above),
            _ => None,
        }
    }

    /// The order the workspace gives the pages under `page`, once read.
    pub(crate) fn order_of(&self, page: PageId) -> Option<Vec<PageId>> {
        let rows = self.orders.get(&page)?.ready()?;
        Some(rows.clone())
    }

    fn listed_pages(&self) -> Vec<PageId> {
        let home = self.places.1.iter();
        (std::iter::once(&self.places.0).chain(home))
            .filter_map(|held| held.listed()?.ok())
            .flat_map(|listed| listed.iter().map(|listed| listed.page.id))
            .collect()
    }

    fn filed_ask(&self) -> Option<hierarchy::ask::Where> {
        let addresses: Vec<String> = self
            .listed_pages()
            .into_iter()
            .filter_map(address)
            .collect();
        (!addresses.is_empty()).then_some(hierarchy::ask::Where { addresses })
    }

    /// The places' pages moved: where the workspace files them is asked, standing.
    pub(crate) fn settle_filed(&mut self, cx: Cx) {
        let Some(ask) = self.filed_ask() else {
            self.filed = Live::default();
            return;
        };
        cx.live_then(
            self,
            |view| &mut view.filed,
            ask,
            Some,
            |view, cx| view.read_filed(cx),
            |view, cx| view.tree_moved(cx),
        );
    }

    fn read_filed(&mut self, cx: Cx) {
        let Some(ask) = self.filed_ask() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut *view.filed,
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await }
            },
            |view, cx| view.read_filed(cx),
            |view, cx| view.tree_moved(cx),
        );
    }

    /// Each unfolded page with pages under it has their order read, standing; any other is let go.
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
            cx.live_then(
                self,
                move |view| view.orders.entry(page).or_default(),
                ask,
                |level| Some(ordered(level)),
                move |view, cx| view.read_order(page, cx),
                |view, cx| view.tree_moved(cx),
            );
        }
    }

    fn read_order(&mut self, page: PageId, cx: Cx) {
        let Some(ask) = level_ask(page) else {
            return;
        };
        cx.reread_then(
            self,
            move |view| &mut **view.orders.entry(page).or_default(),
            move |_, cx| {
                let host = cx.host().clone();
                async move { host.query(ask).await.map(ordered) }
            },
            move |view, cx| view.read_order(page, cx),
            |view, cx| view.tree_moved(cx),
        );
    }

    /// A page made under `parent` is filed last under it.
    pub(crate) fn file_under(&mut self, page: PageId, parent: PageId, cx: Cx) {
        let (Some(address), Some(above)) = (address(page), address(parent)) else {
            return;
        };
        let filing = Filing {
            address,
            parent: Parent::Entry(above),
            spot: Spot::Last,
        };
        self.unfolded.insert(parent);
        self.send_filing(
            hierarchy::Op::File {
                filings: vec![filing],
            },
            cx,
        );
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
                hierarchy::Op::File {
                    filings: vec![filing],
                }
            }
            None => hierarchy::Op::Unfile {
                addresses: vec![moved],
            },
        };
        if let Some(parent) = to.parent {
            self.unfolded.insert(parent);
        }
        self.send_filing(op, cx);
    }

    fn send_filing(&mut self, op: hierarchy::Op, cx: Cx) {
        let host = cx.host();
        let sent = async move { host.ask::<Submit<hierarchy::Hierarchy>>(op).await };
        cx.land(sent, |view, sent, cx| {
            match sent {
                Ok(Submitted::Applied { .. }) => {}
                Ok(Submitted::Refused { refusal, .. }) => {
                    view.note = Some(design::sentence(&refusal));
                }
                Ok(Submitted::InDoubt { .. }) => view.note = Some(words::MOVE_IN_DOUBT.into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }
}

fn level_ask(page: PageId) -> Option<hierarchy::ask::Level> {
    Some(hierarchy::ask::Level {
        parent: Parent::Entry(address(page)?),
        page: hierarchy::PageRequest {
            after: None,
            limit: None,
        },
    })
}

fn ordered(level: hierarchy::PageResponse<Placed>) -> Vec<PageId> {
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
