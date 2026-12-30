//! Where the reader goes: a tab or a row, a search, a link opened into the
//! explorer, and a page's link copied out of it. A page left takes with it what was asked for it.
use view::accounts::Principal;
use view::design::Pages;
use view::prelude::*;

use crate::account::OpenAccount;
use crate::block::OpenBlock;
use crate::chain::block_row;
use crate::state::{Here, Linked, Note, Route, hash_of};
use crate::{BlockRow, Explorer, LEAST_LIST};

pub(crate) const COPY_LINK: &str = "explorer-copy-link";
pub(crate) const COPY_CODE: &str = "explorer-copy-code";
pub(crate) const COPY_SENT: &str = "explorer-send-link";
pub(crate) const DONE: &str = "explorer-done";

pub(crate) fn address(chain: &str, route: &Route) -> Option<String> {
    let path = route.path();
    let tail: Vec<&str> = path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();
    ducklink::mint(chain, "explorer", &tail)
}

enum Found {
    Block(BlockRow),
    Tx(Located),
}

impl Explorer {
    pub(crate) fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        if route.listed() {
            self.pages = Pages::root(route);
        } else {
            if !design::one_page(LEAST_LIST, cx) {
                self.pages = Pages::root(self.pages.first().clone());
            }
            self.pages.push(route);
        }
        self.arrive(cx);
    }

    pub(crate) fn step(&mut self, height: u64, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.pages.replace(Route::Block(height));
        self.arrive(cx);
    }

    pub(crate) fn did(&mut self, said: String, cx: &App) {
        self.here.answers.give(DONE, cx);
        self.here.note = Some(Note::Sent(said));
    }

    pub(crate) fn dismiss_note(&mut self, cx: &mut Context<Self>) {
        self.here.note = None;
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        self.here.sheet = None;
        self.form = None;
        self.close_send(cx);
        cx.notify();
    }

    pub(crate) fn leave_page(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.pages.pop();
        self.arrive(cx);
    }

    pub(crate) fn show_list(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.pages = Pages::root(self.pages.top().list());
        self.arrive(cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages.depth()) {
            true => self.leave_page(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        let named = std::str::from_utf8(place).ok().and_then(Route::from_path);
        let route = named.unwrap_or(Route::Overview);
        self.visits.returned();
        self.pages = Pages::root(route.list());
        if !route.listed() {
            self.pages.push(route);
        }
        self.arrive(cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    pub(crate) fn where_it_stands(&self) -> view::Stands {
        let top = self.pages.top();
        match top.listed() {
            true => view::Stands::root().on(top.path()),
            false => view::Stands::page(self.pages.depth(), top.path()),
        }
    }

    fn stay(&mut self, routed: bool, cx: &mut Context<Self>) {
        if routed {
            self.visits.routed();
            self.name_place(cx);
        }
    }

    fn arrive(&mut self, cx: &mut Context<Self>) {
        let top = self.pages.top();
        self.left[top.tab()] = Some(top.clone());
        self.rest_pages(cx);
        self.ask_page(cx);
        self.here = Here::default();
        self.form = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.search.reset("");
        self.name_place(cx);
        cx.notify();
    }

    pub(crate) fn search(&mut self, cx: &mut Context<Self>) {
        let query = self.search.text().trim().to_string();
        self.here.note = None;
        self.here.entered = None;
        self.here.finding = None;
        cx.notify();
        if query.is_empty() {
            return;
        }
        if let Some(walked) = self.walked_to() {
            return self.go(walked.route, cx);
        }
        let digits: String = query.chars().filter(|c| *c != ',').collect();
        if let Ok(height) = digits.parse::<u64>() {
            return self.go(Route::Block(height), cx);
        }
        if let Some(hash) = hash_of(&query) {
            return self.find_hash(hash, None, cx);
        }
        if self.is_looking() {
            self.here.entered = Some(query);
            return;
        }
        if let Some(first) = self.suggestions().into_iter().next() {
            return self.go(first.route, cx);
        }
        self.here.note = Some(Note::NotFound(query));
        cx.notify();
    }

    fn find_hash(&mut self, hash: [u8; 32], link: Option<Linked>, cx: &mut Context<Self>) {
        let routed = link.is_some();
        let listed = self.chain.blocks.iter().find(|block| block.id == hash);
        let known = match (self.place_of(&hash), listed) {
            (Some(TxPlace { height, position }), _) => Some(Route::Tx {
                height,
                position,
                by: None,
            }),
            (None, Some(block)) => Some(Route::Block(block.height)),
            (None, None) => None,
        };
        if let Some(at) = known {
            if routed {
                self.visits.routed();
            }
            return self.go(at, cx);
        }
        let host = cx.host();
        let found = async move {
            let by_id = BlockAsk {
                by: BlockRef::Id(hash),
                most: 0,
            };
            if let Some(block) = host.ask::<ChainBlock>(by_id).await? {
                return Ok::<_, Error>(Some(Found::Block(block_row(block))));
            }
            let by_hash = TxAsk {
                tx: TxRef::Hash(hash),
                most: 0,
            };
            Ok(host.ask::<ChainTx>(by_hash).await?.map(Found::Tx))
        };
        let listed_from = self.chain.listed_from;
        let typed = self.search.text();
        self.here.finding = Some(cx.land(found, move |view, found, cx| {
            let is_asked = routed || view.search.text() == typed;
            if !is_asked {
                return;
            }
            match found {
                Ok(Some(Found::Block(row))) => {
                    let route = Route::Block(row.height);
                    view.open_block = Some(cx.new(|_| OpenBlock::holding(row)));
                    if routed {
                        view.visits.routed();
                    }
                    view.go(route, cx);
                }
                Ok(Some(Found::Tx(located))) => {
                    let route = Route::Tx {
                        height: located.height,
                        position: located.position,
                        by: None,
                    };
                    view.hold_tx(located, cx);
                    if routed {
                        view.visits.routed();
                    }
                    view.go(route, cx);
                }
                Ok(None) => {
                    view.here.note = Some(Note::NoSuchHash { listed_from, link });
                    view.stay(routed, cx);
                }
                Err(refusal) => {
                    view.here.note = Some(Note::Refused(design::sentence(&refusal)));
                    view.stay(routed, cx);
                }
            }
            cx.notify();
        }));
    }

    pub(crate) fn open_route(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some((program, op)) = crate::sending::linked(route) {
            self.visits.routed();
            self.go(Route::Program(program), cx);
            return self.open_send(&op, cx);
        }
        if let Some(opened) = Route::from_path(route) {
            self.visits.routed();
            return self.go(opened, cx);
        }
        let hashed = (route
            .strip_prefix("block/")
            .map(|hash| (hash, Linked::Block)))
        .or_else(|| route.strip_prefix("tx/").map(|hash| (hash, Linked::Tx)))
        .and_then(|(hash, link)| Some((hash_of(hash)?, link)));
        if let Some((hash, link)) = hashed {
            return self.find_hash(hash, Some(link), cx);
        }
        self.here.note = Some(Note::Unlinked(route.to_owned()));
        self.stay(true, cx);
        cx.notify();
    }

    pub(crate) fn link(&self, route: &Route) -> Option<String> {
        address(&self.session_chain, route)
    }

    pub(crate) fn dm_link(&self, page: &OpenAccount) -> Option<String> {
        let account = page.account()?;
        let keeps_rooms = self.rooms.program()?;
        if !page.may_be_written() {
            return None;
        }
        let me = self.reader.account?;
        let principal = Principal::Account(account.number);
        let face = self.accounts.names().face(&principal)?;
        if !rooms_trait::direct::offers(me, face) {
            return None;
        }
        let room = rooms_trait::direct::with(me, face);
        ducklink::mint(&self.session_chain, keeps_rooms, &[&room])
    }

    pub(crate) fn copy(&mut self, text: String, control: &'static str, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ClipboardWrite>(text);
        self.here.copying = Some(cx.land(ask, move |view, copied, cx| {
            view.here.note = match copied {
                Ok(()) => {
                    view.here.answers.give(control, cx);
                    None
                }
                Err(refusal) => Some(Note::Refused(design::sentence(&refusal))),
            };
            cx.notify();
        }));
    }
}
