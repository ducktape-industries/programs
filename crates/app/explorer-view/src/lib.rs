//! Explorer: the chain as this node lists it. Block facts come from the window (`chain.facts`, the
//! last [`WINDOW`] blocks, followed at the head), a list's transactions a range at a time from
//! `chain.txs`, one transaction whole from `chain.tx`, the rest from activity and the system programs.

#[macro_use(say)]
extern crate view as _;

mod account;
mod accounts;
mod acting;
mod actions;
mod block;
mod chain;
mod days;
mod decode;
mod load;
mod opened;
mod program;
mod queries;
mod sending;
mod sent;
mod state;
mod suggest;
mod tx;
mod txs;
pub(crate) mod ui;
mod watch;
mod words;

pub use chain::{BlockRow, Chain, TxRow};
pub use state::{Explorer, Network, Note, Route};
pub use txs::TxList;

use view::accounts::{Accounts, Counts};
use view::prelude::*;

pub const WINDOW: usize = 1_000;

pub(crate) const LEAST_LIST: view::Rems = design::rem(320.);

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Explorer>;

impl View for Explorer {
    const NAME: &'static str = crate::sentences::explorer.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/compass.svg";
    const TINT: Tint = Tint::Lime;
    const GROUP: &'static str = crate::sentences::monitor.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
        Capability::Host,
        Capability::Clock,
        Capability::Clipboard,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(640.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.counts = Counts::follow(cx, |view| &mut view.counts);
        self.watch(cx);
        cx.follow_running(
            self,
            chat_contract::PROGRAM,
            |view| &mut view.chat,
            |_, _| {},
        );
        self.hear_tx(cx);
        self.read_all(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.draw_begins();
        match design::one_page(LEAST_LIST, cx) {
            true => ui::phone::render(self, window.ladder(), cx),
            false => ui::render(self, cx),
        }
    }
}

export_view!(Explorer);

#[cfg(test)]
mod tests;

view::sentences!();
