//! Whose updates this network takes: each network release can follow, how it is followed, and what a
//! press on it sends (README).
use crosspond_contract::NetworkId;
use futures::future::try_join_all;
use release_contract::{Follow, LinkId, Op, STABLE, Wanted};
use releaser::Releaser;
use schedule_view::{Reader, Way};
use valset_contract::{Motion, Part};
use view::host::all_pages;
use view::prelude::*;
use vote_view::open;

use crate::votes::of_a_role;
use crate::web::{self, State};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Following {
    pub networks: Vec<Network>,
    pub way: Option<Way>,
    pub installer: Option<Installer>,
    pub releaser: Releaser,
    account: Option<u64>,
}

/// release's own account, whether it asks to put new code under what runs, and whether it may.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installer {
    pub account: u64,
    pub asks: bool,
    pub may: bool,
}

/// The network a row is about: the other end of a link, or one followed as soon as a link to it is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Whom {
    Linked(LinkId),
    Unlinked(NetworkId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub whom: Whom,
    pub name: String,
    pub followed: Option<Followed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Followed {
    pub channel: String,
    pub stands: Stands,
    auto: bool,
    ring: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Sends,
    LinkClosed,
    Refused(String),
    /// No link to it is up, and why the last try opened none.
    Unlinked(Option<String>),
    /// As above, where no computer here runs Egress, over which the two networks link.
    NeedsEgress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Follow,
    Unfollow,
    TurnOn,
    TurnOff,
    Seek,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Follow => "follow",
            Act::Unfollow => "unfollow",
            Act::TurnOn => "turn-on",
            Act::TurnOff => "turn-off",
            Act::Seek => "try-again",
        }
    }
}

/// What a press comes to: an op of release's own from whoever holds its name, or a vote to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Sends(Op),
    Asks(Motion),
    /// crosspond asks the network's public node once more.
    Seeks(NetworkId),
    NotTheirs,
}

impl Network {
    fn new(follow: Follow, name: String) -> Self {
        use release_contract::Following;
        let stands = match follow.state {
            Following::Asking | Following::Following => Stands::Sends,
            Following::LinkClosed => Stands::LinkClosed,
            Following::Refused { why } => Stands::Refused(why),
        };
        Self {
            whom: Whom::Linked(follow.link),
            name,
            followed: Some(Followed {
                channel: follow.channel,
                stands,
                auto: follow.auto,
                ring: follow.ring,
            }),
        }
    }

    fn wanted(wanted: Wanted, name: String, stands: Stands) -> Self {
        Self {
            whom: Whom::Unlinked(wanted.network),
            name,
            followed: Some(Followed {
                channel: wanted.channel,
                stands,
                auto: wanted.auto,
                ring: wanted.ring,
            }),
        }
    }

    pub fn name_and_channel(&self) -> String {
        match &self.followed {
            Some(followed) => title(&self.name, &followed.channel),
            None => self.name.clone(),
        }
    }

    pub fn key(&self) -> String {
        let whom = match &self.whom {
            Whom::Linked(link) => link.to_string(),
            Whom::Unlinked(network) => abi::hex(network),
        };
        match &self.followed {
            Some(followed) => format!("{whom}-{}", followed.channel),
            None => whom,
        }
    }
}

impl Following {
    pub fn caption(&self) -> String {
        let followed = self.networks.iter();
        let followed = followed.filter(|network| network.followed.is_some());
        let named: Vec<String> = followed.map(Network::name_and_channel).collect();
        match named.is_empty() {
            true => say!(no_network_yet).to_owned(),
            false => named.join(", "),
        }
    }

    pub fn is_automatic(&self, network: &Network) -> bool {
        let is_set = network
            .followed
            .as_ref()
            .is_some_and(|followed| followed.auto);
        let may = self
            .installer
            .as_ref()
            .is_some_and(|installer| installer.may);
        is_set && may
    }

    pub fn press(&self, network: &Network, act: Act) -> Press {
        let link = match network.whom {
            Whom::Linked(link) => link,
            Whom::Unlinked(whose) => return self.press_unlinked(whose, network, act),
        };
        let Some(followed) = &network.followed else {
            let follow = Op::Follow {
                link,
                channel: STABLE.to_owned(),
                auto: false,
                ring: self.account,
            };
            return match act {
                Act::Follow => self.by_its_holder(follow),
                _ => Press::NotTheirs,
            };
        };
        let channel = followed.channel.clone();
        let settings = |auto| Op::Settings {
            link,
            channel: channel.clone(),
            auto,
            ring: followed.ring.or(self.account),
        };
        match act {
            Act::Follow | Act::Seek => Press::NotTheirs,
            Act::Unfollow => self.by_its_holder(Op::Unfollow { link, channel }),
            Act::TurnOff => self.by_its_holder(settings(false)),
            Act::TurnOn => self.by_vote(&settings(true), followed.auto),
        }
    }

    fn press_unlinked(&self, whose: NetworkId, network: &Network, act: Act) -> Press {
        let followed = network.followed.as_ref();
        match (act, followed) {
            (Act::Unfollow, Some(followed)) => self.by_its_holder(Op::UnfollowNetwork {
                network: whose,
                channel: followed.channel.clone(),
            }),
            (Act::Seek, Some(followed)) => match (&followed.stands, self.account) {
                (Stands::Unlinked(Some(_)) | Stands::NeedsEgress, Some(_)) => Press::Seeks(whose),
                _ => Press::NotTheirs,
            },
            _ => Press::NotTheirs,
        }
    }

    fn by_its_holder(&self, op: Op) -> Press {
        match self.way {
            Some(Way::Held) => Press::Sends(op),
            Some(Way::Vote) => Press::Asks(by_release(&op).motion()),
            None => Press::NotTheirs,
        }
    }

    /// Release asks for the right to install by itself as its channel is set to, and the same vote
    /// gives it, in that order: programs refuses the right while release does not ask.
    fn by_vote(&self, sets_it: &Op, is_set: bool) -> Press {
        let (Some(installer), Some(_)) = (&self.installer, self.account) else {
            return Press::NotTheirs;
        };
        let lets_it = programs_contract::Op::LetUpdate {
            account: installer.account,
            may: true,
        };
        let has_asked = is_set & installer.asks;
        let sets_it = (!has_asked).then(|| by_release(sets_it));
        let lets_it =
            (!installer.may).then(|| of_a_role(abi::role::PROGRAMS, abi::encode(&lets_it)));
        let parts = sets_it.into_iter().chain(lets_it).collect();
        updating::motion_of(parts).map_or(Press::NotTheirs, Press::Asks)
    }
}

fn by_release(op: &Op) -> Part {
    of_a_role(release_contract::ROLE, abi::encode(op))
}

/// Whether an open vote is for what `motion` is for, whomever either has release tell of what comes.
pub fn is_the_same(vote: &open::Vote, motion: &Motion) -> bool {
    let told = |motions: Vec<Motion>| -> Vec<Motion> {
        let motions = motions.into_iter();
        motions.map(whoever_it_tells).collect()
    };
    told(vote.motions()) == told(open::motions(motion))
}

fn whoever_it_tells(motion: Motion) -> Motion {
    let release = match &motion {
        Motion::Role { role, op } if role == release_contract::ROLE => abi::decode::<Op>(op).ok(),
        _ => None,
    };
    let Some(mut op) = release else {
        return motion;
    };
    if let Op::Follow { ring, .. } | Op::FollowNetwork { ring, .. } | Op::Settings { ring, .. } =
        &mut op
    {
        *ring = None;
    }
    by_release(&op).motion()
}

pub fn title(network: &str, channel: &str) -> String {
    match channel {
        STABLE => network.to_owned(),
        channel => format!("{network}, {channel}"),
    }
}

pub fn words(act: Act, network: &str) -> String {
    match act {
        Act::Follow => say!(follow_network, network),
        Act::Unfollow => say!(unfollow_network, network),
        Act::TurnOn => say!(install_updates_from_network_automatically, network),
        Act::TurnOff => say!(install_updates_from_network_by, network),
        Act::Seek => say!(link_with_network, network),
    }
}

/// What an op of release does to whom the network follows, none for one that does nothing to it.
pub async fn said(host: &Host, op: &[u8]) -> Option<String> {
    let op = abi::decode::<Op>(op).ok()?;
    let (act, whom, channel) = match op {
        Op::Follow { link, channel, .. } => (Act::Follow, Whom::Linked(link), channel),
        Op::Unfollow { link, channel } => (Act::Unfollow, Whom::Linked(link), channel),
        Op::FollowNetwork {
            network,
            channel,
            auto,
            ..
        } => match auto {
            true => (Act::TurnOn, Whom::Unlinked(network), channel),
            false => (Act::Follow, Whom::Unlinked(network), channel),
        },
        Op::UnfollowNetwork { network, channel } => {
            (Act::Unfollow, Whom::Unlinked(network), channel)
        }
        Op::Settings {
            link,
            channel,
            auto,
            ..
        }
        | Op::SettingsEdit {
            link,
            channel,
            auto: Some(auto),
            ..
        } => match auto {
            true => (Act::TurnOn, Whom::Linked(link), channel),
            false => (Act::TurnOff, Whom::Linked(link), channel),
        },
        _ => return None,
    };
    let name = match whom {
        Whom::Linked(link) => {
            let name = name(host, link).await;
            name.unwrap_or_else(|_| say!(link_link, link))
        }
        Whom::Unlinked(network) => {
            let name = name_of(host, network).await;
            name.unwrap_or_else(|_| unnamed(network))
        }
    };
    Some(words(act, &title(&name, &channel)))
}

pub async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
    let called = host.query(crosspond_contract::ask::Called { link }).await?;
    Ok(called.unwrap_or_else(|| say!(link_link, link)))
}

fn unnamed(network: NetworkId) -> String {
    say!(network_network, network = abi::hex(&network)[..8])
}

/// A network by its link's name, or by the name the founding offered it by while there is none.
async fn name_of(host: &Host, network: NetworkId) -> Result<String, Error> {
    let to = crosspond_contract::ask::To {
        network,
        after: None,
        limit: Some(1),
    };
    let (links, _) = host.query(to).await?;
    if let Some(link) = links.first() {
        return name(host, *link).await;
    }
    let offered = all_pages(|after| {
        let after = after.and_then(|after| after.try_into().ok());
        let page = host.query(crosspond_contract::ask::Offered { after, limit: None });
        async move {
            let (offered, next) = page.await?;
            Ok((offered, next.map(Vec::from)))
        }
    });
    let mut offered = offered.await?.into_iter();
    let offer = offered.find(|offer| offer.network == network);
    Ok(offer.map_or_else(|| unnamed(network), |offer| offer.name))
}

async fn unlinked(host: &Host, wanted: Wanted) -> Result<Network, Error> {
    let network = wanted.network;
    let reaching = host.query_where_known(crosspond_contract::ask::Reaching { network });
    let (name, reaching) = futures::join!(name_of(host, network), reaching);
    let (name, reaching) = (name?, reaching?.flatten());
    let why = reaching.and_then(|reaching| reaching.why);
    let needs_egress = why.is_some() && needs_egress(host).await?;
    let stands = match needs_egress {
        true => Stands::NeedsEgress,
        false => Stands::Unlinked(why),
    };
    Ok(Network::wanted(wanted, name, stands))
}

async fn needs_egress(host: &Host) -> Result<bool, Error> {
    let web = web::read(host.clone()).await?;
    Ok(web.is_some_and(|web| web.state == State::NeedsNode))
}

async fn installer(host: &Host, program: String) -> Result<Option<Installer>, Error> {
    let asked = identity_contract::ask::OfProgram { program };
    let Some(account) = host.query(asked).await? else {
        return Ok(None);
    };
    let may = host.query_where_known(programs_contract::ask::MayUpdate { account });
    let may = may.await?;
    Ok(may.map(|may| Installer {
        account,
        asks: may.is_some(),
        may: may == Some(true),
    }))
}

pub async fn read(host: Host, reader: Reader) -> Result<Option<Following>, Error> {
    let host = &host;
    let Some(releaser) = releaser::here(host).await? else {
        return Ok(None);
    };
    let follows = releaser.all(host, |page| release_contract::ask::Follows { page });
    let followable =
        releaser.all_where_known(host, |page| release_contract::ask::Followable { page });
    let wanted = releaser.all_where_known(host, |page| release_contract::ask::Wanted { page });
    let (follows, followable, wanted) = futures::join!(follows, followable, wanted);
    let (follows, followable) = (follows?, followable?);
    let wanted = wanted?.unwrap_or_default();
    let is_stable = |link: &LinkId| {
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, follow.channel.as_str()) == (*link, STABLE))
    };
    let followable_now = followable.iter().flatten().copied();
    let not_yet: Vec<LinkId> = followable_now.filter(|link| !is_stable(link)).collect();
    let not_yet = not_yet.into_iter().map(|link| async move {
        Ok::<_, Error>(Network {
            whom: Whom::Linked(link),
            name: name(host, link).await?,
            followed: None,
        })
    });
    let followed = follows.into_iter().map(|follow| async move {
        let name = name(host, follow.link).await?;
        Ok::<_, Error>(Network::new(follow, name))
    });
    let wanted = wanted.into_iter().map(|wanted| unlinked(host, wanted));
    let (mut networks, followed, wanted) = futures::try_join!(
        try_join_all(not_yet),
        try_join_all(followed),
        try_join_all(wanted)
    )?;
    networks.extend(followed);
    networks.extend(wanted);
    if networks.is_empty() {
        return Ok(None);
    }
    networks.sort_by_cached_key(|network| (network.name_and_channel(), network.whom));
    let installer = async {
        match followable.is_some() {
            true => installer(host, releaser.program.clone()).await,
            false => Ok(None),
        }
    };
    let (is_held, installer) = futures::try_join!(
        schedule_view::holds_name(host, &reader, &releaser.program),
        installer,
    )?;
    Ok(Some(Following {
        networks,
        way: match (is_held, reader.account) {
            (true, _) => Some(Way::Held),
            (false, Some(_)) => Some(Way::Vote),
            (false, None) => None,
        },
        installer,
        releaser,
        account: reader.account,
    }))
}
