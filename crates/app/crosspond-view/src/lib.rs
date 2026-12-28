//! Crosspond: this network's links to other networks, the open link's owed packets and receipts, the
//! ports and their holder. The list and the holder are read here; what one link shows is `link.rs`'s.

#[macro_use(say)]
extern crate view as _;

mod crossing;
mod link;
#[cfg(test)]
mod tests;
mod ui;

use crosspond_contract::{Holder, LinkId, Listed, ask};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::host::Page;
use view::methods::{ChainHeads, HostSession};
use view::prelude::*;

use link::OpenLink;

#[derive(Default, Serialize, Deserialize)]
pub struct Links {
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    holder: Reread<Holder>,
    #[serde(skip)]
    links: Option<Paged<Listed, Links>>,
    #[serde(skip)]
    open: Option<Entity<OpenLink>>,
    #[serde(skip)]
    tip_time: Option<u64>,
    #[serde(skip)]
    answers: design::Answers,
}

impl View for Links {
    const NAME: &'static str = "Crosspond";
    const DESCRIPTION: &'static str = "This network's links to other networks: each link's state, the packets it owes, the receipts it keeps, its ports and who holds them.";
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/arrow-right-left.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Host,
        Capability::Clock,
        Capability::Clipboard,
    ];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostSession>((), |links, session, cx| match session {
            Ok(_) => links.read(cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |links, head, cx| match head {
            Ok(head) => {
                let drawn = links.oldest_owed();
                links.tip_time = Some(head.time);
                if links.oldest_owed() != drawn {
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.read(cx);
    }
}

impl Links {
    fn read(&mut self, cx: &mut Context<Self>) {
        link::ask_if_refused(&mut self.holder);
        cx.stand(
            self,
            |links| &mut links.holder,
            ask::Holder,
            |holder| holder,
            |_, _| {},
        );
        match &mut self.links {
            Some(links) => {
                if links.failed().or(links.refused()).is_some() {
                    links.reread(cx);
                }
            }
            None => {
                let links = Paged::new(
                    |reading, after| listed(reading.host(), after),
                    |links: &mut Self| links.links.as_mut(),
                    cx,
                );
                self.links = Some(links.on_moved(Self::open_first));
            }
        }
        if let Some(open) = &self.open {
            open.update(cx, OpenLink::read);
        }
    }

    fn open_first(&mut self, cx: &mut Context<Self>) {
        if self.open.is_some() {
            return;
        }
        let listed = self.links.as_ref().map_or(&[][..], |links| links.rows());
        let first = listed.iter().find(|link| !link.closed).or(listed.first());
        if let Some(link) = first.map(|first| first.link) {
            self.pick_link(link, cx);
        }
    }

    fn pick_link(&mut self, link: LinkId, cx: &mut Context<Self>) {
        let is_open = self.open_link() == Some(link);
        if is_open {
            return self.in_open(cx, OpenLink::close_packet);
        }
        self.open = Some(cx.new(|cx| OpenLink::open(link, cx)));
        cx.notify();
    }

    fn open_link(&self) -> Option<LinkId> {
        self.open.as_ref().map(|open| open.get().link)
    }

    fn oldest_owed(&self) -> Option<String> {
        self.open.as_ref()?.get().oldest(self.tip_time)
    }

    fn in_open(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut OpenLink, &mut Context<OpenLink>),
    ) {
        if let Some(open) = &self.open {
            open.update(cx, change);
        }
    }

    fn more_links(&mut self, cx: &mut Context<Self>) {
        if let Some(links) = &mut self.links {
            links.more(cx);
            cx.notify();
        }
    }
}

async fn listed(host: Host, after: Option<Vec<u8>>) -> Result<Page<Listed>, Error> {
    let after = after.and_then(|at| at.try_into().ok());
    let after = after.map(LinkId::from_be_bytes);
    let (links, next) = host.query(ask::Links { after, limit: None }).await?;
    Ok((links, next.map(|link| link.to_be_bytes().to_vec())))
}

impl Render for Links {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

export_view!(Links);

view::sentences!();
