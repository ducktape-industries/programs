//! The networks whose updates come here: the name each goes by, and whether what it sends installs by
//! itself. Who is followed is changed on release's own screen, which About this network frames (README).
use futures::future::try_join_all;
use release_contract::{Follow, LinkId, STABLE};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::channel::Sent;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Senders {
    networks: Vec<Sender>,
    installs: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Sender {
    link: LinkId,
    channel: String,
    name: String,
    auto: bool,
}

impl Senders {
    fn sender(&self, link: LinkId, channel: &str) -> Option<&Sender> {
        let mut networks = self.networks.iter();
        networks.find(|sender| (sender.link, sender.channel.as_str()) == (link, channel))
    }

    pub fn title(&self, link: LinkId, channel: &str) -> Option<String> {
        let sender = self.sender(link, channel)?;
        Some(titled(&sender.name, channel))
    }

    pub fn is_automatic(&self, link: LinkId, channel: &str) -> bool {
        let sender = self.sender(link, channel);
        self.installs && sender.is_some_and(|sender| sender.auto)
    }
}

/// A network and the channel of it that is followed, as one name.
pub fn titled(network: &str, channel: &str) -> String {
    match channel {
        STABLE => network.to_owned(),
        channel => format!("{network}, {channel}"),
    }
}

pub async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
    let asked = crosspond_trait::ask::Link { link, role: None };
    let called = host.query(asked).await?.and_then(|linked| linked.called);
    Ok(called.unwrap_or_else(|| say!(link_link, link)))
}

async fn sender(host: &Host, follow: Follow) -> Result<Sender, Error> {
    let link = follow.link;
    Ok(Sender {
        link,
        channel: follow.channel,
        name: name(host, link).await?,
        auto: follow.auto,
    })
}

pub async fn read(host: &Host, sent: Sent) -> Result<Option<Senders>, Error> {
    let networks = sent.follows.into_iter().map(|follow| sender(host, follow));
    Ok(Some(Senders {
        networks: try_join_all(networks).await?,
        installs: schedule_view::updates_every_name(host, &sent.releaser.program).await?,
    }))
}
