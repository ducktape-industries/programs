//! Whether a link opens the page to somebody with no account, as identity keeps such links, and the
//! reader's press that closes the ones she may close.
use abi::open::Open;
use identity_contract::{Op, OutsideLink, ResourceAddress, ask};
use pages_contract::{PROGRAM, PageId, PageRequest, PageRows, discussed};
use view::methods::Submit;
use view::prelude::*;

use crate::{Cx, Pages, words};

const LINKS: u64 = 20;

#[derive(Default)]
pub(crate) struct Outside {
    links: Reread<Links>,
    operates: Reread<bool>,
    pub(crate) asks_to_close: bool,
    pub(crate) slid: view::design::Slid,
    closing: Option<Task<()>>,
}

/// The first links that open the page, and whether more may stand.
#[derive(Debug, Default, PartialEq)]
struct Links {
    first: Vec<OutsideLink>,
    more: bool,
}

impl Links {
    fn of(read: PageRows<Open<OutsideLink>>) -> Self {
        Self {
            first: read.items.iter().filter_map(Open::read).collect(),
            more: read.next.is_some(),
        }
    }
}

fn place(page: PageId) -> ResourceAddress {
    ResourceAddress {
        program: PROGRAM.to_owned(),
        kind: discussed::PAGE.to_owned(),
        id: page.to_string(),
    }
}

impl Outside {
    pub(crate) fn is_closing(&self) -> bool {
        self.closing.is_some()
    }
}

impl Pages {
    pub(crate) fn settle_outside(&mut self, cx: Cx) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let links = ask::OutsideLinks {
            place: Some(place(page)),
            page: PageRequest::first(LINKS),
        };
        cx.stand(
            self,
            |view| &mut view.open_page.outside.links,
            links,
            Links::of,
            |_, _| {},
        );
        let Some(account) = self.me.filter(|_| self.is_open_outside()) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open_page.outside.operates,
            ask::Operates { account },
            |operates| operates,
            |_, _| {},
        );
    }

    pub(crate) fn is_open_outside(&self) -> bool {
        let links = self.open_page.outside.links.ready();
        links.is_some_and(|links| !links.first.is_empty() | links.more)
    }

    /// The keys of the links that this reader may close: her own, and each where she operates the
    /// network.
    fn links_to_close(&self) -> Vec<Vec<u8>> {
        let outside = &self.open_page.outside;
        let (Some(links), Some(me)) = (outside.links.ready(), self.me) else {
            return Vec::new();
        };
        let operates = outside.operates.ready() == Some(&true);
        let hers = links
            .first
            .iter()
            .filter(|link| operates | (link.by == Some(me)));
        hers.map(|link| link.key.clone()).collect()
    }

    pub(crate) fn may_close_outside(&self) -> bool {
        !self.only_reads() & !self.links_to_close().is_empty()
    }

    pub(crate) fn asks_to_close_outside(&mut self, asks: bool, cx: Cx) {
        self.open_page.outside.asks_to_close = asks;
        cx.notify();
    }

    pub(crate) fn close_outside(&mut self, cx: Cx) {
        if self.open_page.outside.is_closing() {
            return;
        }
        let closed = close_each(cx.host(), self.links_to_close());
        let closing = cx.hear(closed, |view, refused, cx| {
            let outside = &mut view.open_page.outside;
            outside.closing = None;
            outside.asks_to_close = false;
            if let Some(refused) = refused {
                view.says_of_the_page(refused);
            }
            cx.notify();
        });
        self.open_page.outside.closing = Some(closing);
        cx.notify();
    }
}

async fn close_each(host: Host, keys: Vec<Vec<u8>>) -> Option<String> {
    for key in keys {
        let close = Op::CloseOutside { key };
        let sent = host.ask::<Submit<identity_contract::Contract>>(close).await;
        let ended = host.ended(identity_contract::PROGRAM, sent).await;
        let refused = words::not_done(&ended);
        if refused.is_some() {
            return refused;
        }
    }
    None
}
