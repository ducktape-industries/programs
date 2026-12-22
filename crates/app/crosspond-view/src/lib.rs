//! Crosspond: this network's links to other networks, each link's owed packets and receipts, its
//! ports and their holder, read from crosspond while the view is open.
mod crossing;
#[cfg(test)]
mod tests;
mod ui;

use serde::{Deserialize, Serialize};
use view::methods::{ChainHeads, HostSession};
use view::prelude::*;

pub use crossing::Crossing;

#[derive(Default, Serialize, Deserialize)]
pub struct Links {
    #[serde(skip)]
    pub(crate) crossing: Reread<Crossing>,
    #[serde(skip)]
    pub(crate) link: Option<crosspond_contract::LinkId>,
    #[serde(skip)]
    pub(crate) packet: Option<crossing::OpenPacket>,
    #[serde(skip)]
    pub(crate) queue_whole: bool,
    #[serde(skip)]
    pub(crate) tip_time: Option<u64>,
}

impl View for Links {
    const NAME: &'static str = "Crosspond";
    const DESCRIPTION: &'static str = "This network's links to other networks: each link's state, the packets it owes, the receipts it keeps, its ports and who holds them.";
    const ICON: &'static str = "icons/arrow-right-left.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Host,
        Capability::Clock,
    ];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |links, session, cx| match session {
            Ok(_) => links.read_crossing(cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |links, head, cx| match head {
            Ok(head) => {
                let oldest = |links: &Links| {
                    let crossing = links.crossing.ready()?;
                    crossing.oldest(links.tip_time)
                };
                let drawn = oldest(links);
                links.tip_time = Some(head.time);
                if oldest(links) != drawn {
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<crosspond_contract::Contract>>((), |links, change, cx| match change {
            Ok(_) => links.read_crossing(cx),
            Err(refusal) => cx.log_refused("crosspond's changes", &refusal),
        })
        .detach();
        self.read_crossing(cx);
    }
}

impl Render for Links {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

export_view!(Links);
