//! What is read of the connected node: made when the view attaches, made anew when the app connects to
//! another network, and read again at every head while the page is drawn.
use crate::health::{Blocks, History};
use crate::peers::Peers;
use crate::storage::Storage;
use crate::tip::Tip;
use crate::traffic::Traffic;
use crate::{Nodes, Pick, tell};
use view::prelude::*;

impl Nodes {
    pub(crate) fn connect(&mut self, cx: &mut Context<Self>) {
        cx.host().ask_refused_anew();
        if self.pick == Pick::Adding {
            (self.pick, self.opened) = (Pick::Network, false);
        }
        let tip = match self.tip.take() {
            Some(restored) => restored,
            None => cx.new(|_| Tip::default()),
        };
        let newest = match self.newest.take() {
            Some(restored) => restored,
            None => cx.new(|_| Blocks::default()),
        };
        let history = match self.history.take() {
            Some(restored) => restored,
            None => cx.new(|_| History::default()),
        };
        let traffic = cx.new(|_| Traffic::default());
        self.following = Some(cx.observe(&tip, |view, _, cx| {
            view.opens_as_led(cx);
            view.pane_moved(cx);
        }));
        tip.update(cx, Tip::read);
        newest.update(cx, |newest, cx| newest.follow(&tip, cx));
        history.update(cx, |history, cx| history.follow(&newest, &tip, cx));
        traffic.update(cx, Traffic::read);
        self.tip = Some(tip);
        self.newest = Some(newest);
        self.history = Some(history);
        self.traffic = Some(traffic);
        self.peers = Some(cx.new(|_| Peers::default()));
        self.storage = Some(cx.new(|_| Storage::default()));
        self.follow_seats(cx);
        self.pane_moved(cx);
        self.read_the_members_and_the_disk(cx);
        self.watch_heads(cx);
        self.read(cx);
        self.list_the_others(cx);
    }

    fn follow_seats(&mut self, cx: &mut Context<Self>) {
        let identity = abi::role::IDENTITY;
        cx.follow_seat(self, identity, |view| &mut view.seats.identity, |_, _| {});
        let runner = runner_trait::NAME;
        cx.follow_seat(self, runner, |view| &mut view.seats.runner, |_, _| {});
        let software = software_trait::NAME;
        cx.follow_seat(self, software, |view| &mut view.seats.software, |_, _| {});
        let votes = abi::role::VALIDATORS;
        cx.follow_seat(self, votes, |view| &mut view.seats.votes, |_, _| {});
        let blobs = abi::role::BLOBS;
        cx.follow_seat(self, blobs, |view| &mut view.seats.blobs, |_, _| {});
    }

    pub(crate) fn network_changed(&mut self, cx: &mut Context<Self>) {
        let kept = std::mem::take(self);
        *self = Nodes {
            pick: kept.pick,
            opened: kept.opened,
            visits: kept.visits,
            led: kept.led,
            is_hidden: kept.is_hidden,
            chain: kept.chain,
            accounts: kept.accounts,
            ..Nodes::default()
        };
        self.connect(cx);
        self.visits.replaces();
        self.name_the_page(cx);
        cx.notify();
    }

    pub(crate) fn drawn(&mut self, is_drawn: bool, cx: &mut Context<Self>) {
        self.is_hidden = !is_drawn;
        self.watch_heads(cx);
        if is_drawn {
            self.read_the_node(cx);
        }
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        cx.host().ask_refused_anew();
        self.watch_heads(cx);
        tell(&self.tip, cx, Tip::retry);
        tell(&self.history, cx, History::retry);
        tell(&self.traffic, cx, Traffic::read);
        self.read_the_members_and_the_disk(cx);
        cx.notify();
    }

    fn watch_heads(&mut self, cx: &mut Context<Self>) {
        self.heads = (!self.is_hidden).then(|| {
            cx.follow_then::<ChainHeads>(
                (),
                |view, head, cx| match head {
                    Ok(_) => view.head(cx),
                    Err(refusal) => view.silent(refusal, cx),
                },
                |view, refused, cx| {
                    let ended = || Error::new("unavailable", say!(live_block_stream_ended));
                    view.silent(refused.unwrap_or_else(ended), cx);
                },
            )
        });
    }

    fn head(&mut self, cx: &mut Context<Self>) {
        let is_back = self.tip().silent.is_some();
        if is_back {
            cx.host().ask_refused_anew();
        }
        tell(&self.tip, cx, |tip, cx| tip.hears(None, cx));
        self.read_the_node(cx);
    }

    fn read_the_node(&mut self, cx: &mut Context<Self>) {
        tell(&self.tip, cx, Tip::read);
        tell(&self.traffic, cx, Traffic::at_head);
        self.read_the_members_and_the_disk(cx);
    }

    fn silent(&mut self, refusal: Error, cx: &mut Context<Self>) {
        tell(&self.tip, cx, |tip, cx| tip.hears(Some(refusal), cx));
    }

    fn read_the_members_and_the_disk(&mut self, cx: &mut Context<Self>) {
        tell(&self.peers, cx, Peers::read);
        tell(&self.storage, cx, Storage::read);
    }
}
