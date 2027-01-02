//! Whose updates this network takes: each network release can follow, how it is followed, and what a press on it sends.
use abi::{NetworkId, role};
use crosspond_role::ask::{To, Unlinked};
use futures::future::try_join_all;
use halo_role::Call;
use release_contract::{Follow, LinkId, Op, STABLE, Wanted};
use releaser::Releaser;
use schedule_view::{Reader, Way};
use validators_role::{Motion, Part};
use view::prelude::*;
use vote_view::open::{self, of_a_role};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Following {
    pub networks: Vec<Network>,
    pub way: Option<Way>,
    pub installer: Option<Installer>,
    pub releaser: Releaser,
    /// The program over which two networks link, by the name it runs by here.
    pub egress: Option<String>,
    account: Option<u64>,
}

/// release's own account where a program here can be let install by itself, whether it asks to be, and whether it is.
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
    /// As above, where no computer here runs Egress for whoever asks, over which the two networks link.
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
    fn word(self) -> &'static str {
        match self {
            Act::Follow => "follow",
            Act::Unfollow => "unfollow",
            Act::TurnOn => "turn-on",
            Act::TurnOff => "turn-off",
            Act::Seek => "try-again",
        }
    }

    /// The press that does it to `network`, by its id.
    pub fn on(self, network: &Network) -> String {
        format!("{}-{}", self.word(), network.key())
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
    /// What an open vote does to whom this network follows, none for one that does nothing to it.
    pub fn says(&self, vote: &open::Vote) -> Option<String> {
        let motions = vote.motions();
        let title = motions.iter().find_map(|motion| self.says_of(motion))?;
        Some(match motions.len() {
            ..=1 => title,
            many => say!(
                title_with_more,
                title,
                more = say!(other_changes, more = many - 1)
            ),
        })
    }

    fn says_of(&self, motion: &Motion) -> Option<String> {
        let Motion::Role { role, op } = motion else {
            return None;
        };
        if role == role::PROGRAMS {
            return self.says_of_its_right(op);
        }
        let op = abi::decode::<Op>(op).ok();
        let op = op.filter(|_| role == release_contract::ROLE)?;
        let (act, whom, channel) = followed_by(op)?;
        Some(words(act, &title(&self.called(whom), &channel)))
    }

    /// Whether release may install what comes by itself, which programs is asked for.
    fn says_of_its_right(&self, op: &[u8]) -> Option<String> {
        let installer = self.installer.as_ref()?;
        let programs_role::Op::LetUpdate { account, may } = programs_role::Op::read(op)? else {
            return None;
        };
        (account == installer.account).then(|| match may {
            true => say!(updates_may_install_by_themselves).to_owned(),
            false => say!(updates_may_no_longer_install).to_owned(),
        })
    }

    fn called(&self, whom: Whom) -> String {
        let mut networks = self.networks.iter();
        let network = networks.find(|network| network.whom == whom);
        match (network, whom) {
            (Some(network), _) => network.name.clone(),
            (None, Whom::Linked(link)) => say!(link_link, link),
            (None, Whom::Unlinked(network)) => unnamed(network),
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
        let lets_it = programs_role::Op::LetUpdate {
            account: installer.account,
            may: true,
        };
        let has_asked = is_set & installer.asks;
        let sets_it = (!has_asked).then(|| by_release(sets_it));
        let lets_it = (!installer.may).then(|| of_a_role(role::PROGRAMS, abi::encode(&lets_it)));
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

fn title(network: &str, channel: &str) -> String {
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

/// Whom an op of release has this network follow, and how, none for one that does nothing to it.
fn followed_by(op: Op) -> Option<(Act, Whom, String)> {
    let turned = |auto| match auto {
        true => Act::TurnOn,
        false => Act::TurnOff,
    };
    Some(match op {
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
        } => (turned(auto), Whom::Linked(link), channel),
        _ => return None,
    })
}

async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
    let linked = crosspond_trait::ask::Link { link, role: None };
    let called = host.query(linked).await?.and_then(|linked| linked.called);
    Ok(called.unwrap_or_else(|| say!(link_link, link)))
}

fn unnamed(network: NetworkId) -> String {
    say!(network_network, network = abi::hex(&network)[..8])
}

/// The name of the link that leads to `network`, none where there is no such link.
pub async fn linked(host: &Host, network: NetworkId) -> Result<Option<String>, Error> {
    let to = To {
        network,
        after: None,
        limit: Some(1),
    };
    let to = host.query_where_offered(to).await?;
    match to.and_then(|(links, _)| links.first().copied()) {
        Some(link) => name(host, link).await.map(Some),
        None => Ok(None),
    }
}

/// A network by its link's name, or by the name it was offered by while no link to it is up.
async fn unlinked(host: &Host, wanted: Wanted, egress: Option<&str>) -> Result<Network, Error> {
    let network = wanted.network;
    let offered = host.query_where_offered(Unlinked { network });
    let (linked, offered) = futures::try_join!(linked(host, network), offered)?;
    let offered = offered.flatten().and_then(|offered| offered.read());
    let (offered, why) = offered.map_or((None, None), |offered| (Some(offered.name), offered.why));
    let name = linked.or(offered).unwrap_or_else(|| unnamed(network));
    let needs_egress = why.is_some() && !runs_for_anyone(host, egress).await?;
    let stands = match needs_egress {
        true => Stands::NeedsEgress,
        false => Stands::Unlinked(why),
    };
    Ok(Network::wanted(wanted, name, stands))
}

/// Whether a computer here runs `program` for whoever asks.
pub async fn runs_for_anyone(host: &Host, program: Option<&str>) -> Result<bool, Error> {
    let Some(program) = program else {
        return Ok(false);
    };
    let anyones = Call {
        labels: Vec::new(),
        caller: None,
    };
    let mut after = None;
    loop {
        let slots = halo_role::ask::Slots {
            program: program.to_owned(),
            node: None,
            taking: Some(anyones.clone()),
            after,
            limit: None,
        };
        let (slots, next) = host.query(slots).await?;
        if !slots.is_empty() {
            return Ok(true);
        }
        if next.is_none() {
            return Ok(false);
        }
        after = next;
    }
}

pub async fn installer(host: &Host, program: &str) -> Result<Option<Installer>, Error> {
    let Some(account) = schedule_view::account_of(host, program).await? else {
        return Ok(None);
    };
    let may = host.query_where_offered(programs_role::ask::MayUpdate { account });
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
    let followable = releaser.all(host, |page| release_contract::ask::Followable { page });
    let wanted = releaser.all(host, |page| release_contract::ask::Wanted { page });
    let (follows, followable, wanted) = futures::try_join!(follows, followable, wanted)?;
    let is_stable = |link: &LinkId| {
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, follow.channel.as_str()) == (*link, STABLE))
    };
    let not_yet = followable.into_iter().filter(|link| !is_stable(link));
    let not_yet: Vec<LinkId> = not_yet.collect();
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
    let egress = host.seated(role::EGRESS).await?;
    let wanted = wanted.into_iter();
    let wanted = wanted.map(|wanted| unlinked(host, wanted, egress.as_deref()));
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
    let (is_held, installer) = futures::try_join!(
        schedule_view::holds_name(host, &reader, &releaser.program),
        installer(host, &releaser.program),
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
        egress,
        account: reader.account,
    }))
}
