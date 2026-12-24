//! Explorer: the chain as this node lists it. Block facts come from the window (`chain.facts`, the
//! last [`WINDOW`] blocks, followed at the head), a list's transactions a range at a time from
//! `chain.txs`, one transaction whole from `chain.tx`, the rest from activity and the system programs.
mod acting;
mod actions;
mod chain;
mod days;
mod decode;
mod load;
mod queries;
mod sending;
mod state;
mod suggest;
pub(crate) mod ui;
mod watch;
mod words;

pub use chain::{BlockRow, Chain, Shown, TxList, TxRow};
pub use state::{Explorer, Network, Note, Route};

use view::accounts::{Accounts, Counts};
use view::prelude::*;

pub const WINDOW: usize = 1_000;

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Explorer>;

impl View for Explorer {
    const NAME: &'static str = "Explorer";
    const DESCRIPTION: &'static str =
        "The chain as this node keeps it: blocks, transactions, accounts and programs.";
    const ICON: &'static str = "icons/compass.svg";
    const TINT: Tint = Tint::Lime;
    const GROUP: &'static str = "Monitor";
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
        self.read_all(cx);
    }
}

impl Render for Explorer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shown.wanted.clear();
        self.rem = window.rem_size().into();
        self.touch = window.touch();
        self.days.keep_midnights();
        self.read_manifest(cx);
        self.read_latest(cx);
        self.read_listed(cx);
        self.read_whole(cx);
        self.read_used(cx);
        self.look(cx);
        if self.touch {
            self.read_rows(cx);
            ui::phone::render(self, cx)
        } else {
            ui::render(self, cx)
        }
    }
}

export_view!(Explorer);

#[cfg(test)]
mod tests;
