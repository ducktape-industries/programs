//! Whose updates this network takes: each network release can follow, how it is followed, and what a
//! press on it sends (README).
use futures::future::try_join_all;
use release_contract::{Follow, LinkId, Op, STABLE};
use releaser::Releaser;
use schedule_view::{Reader, Way, known};
use valset_contract::{Motion, Part};
use view::prelude::*;
use vote_view::open;

use crate::votes::of_a_role;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub link: LinkId,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Follow,
    Unfollow,
    TurnOn,
    TurnOff,
}

/// What a press comes to: an op of release's own from whoever holds its name, or a vote to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Sends(Op),
    Asks(Motion),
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
            link: follow.link,
            name,
            followed: Some(Followed {
                channel: follow.channel,
                stands,
                auto: follow.auto,
                ring: follow.ring,
            }),
        }
    }

    pub fn title(&self) -> String {
        match &self.followed {
            Some(followed) => title(&self.name, &followed.channel),
            None => self.name.clone(),
        }
    }

    pub fn key(&self) -> String {
        match &self.followed {
            Some(followed) => format!("{}-{}", self.link, followed.channel),
            None => self.link.to_string(),
        }
    }
}

impl Following {
    pub fn caption(&self) -> String {
        let followed = self.networks.iter();
        let followed = followed.filter(|network| network.followed.is_some());
        let named: Vec<String> = followed.map(Network::title).collect();
        match named.is_empty() {
            true => "No network yet".to_owned(),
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
        let link = network.link;
        let Some(followed) = &network.followed else {
            let follow = Op::Follow {
                link,
                channel: STABLE.to_owned(),
                auto: false,
                ring: self.account,
            };
            return match act {
                Act::Follow => self.by_its_holder(follow),
                Act::Unfollow | Act::TurnOn | Act::TurnOff => Press::NotTheirs,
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
            Act::Follow => Press::NotTheirs,
            Act::Unfollow => self.by_its_holder(Op::Unfollow { link, channel }),
            Act::TurnOff => self.by_its_holder(settings(false)),
            Act::TurnOn => self.by_vote(&settings(true), followed.auto),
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
    if let Op::Follow { ring, .. } | Op::Settings { ring, .. } = &mut op {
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
        Act::Follow => format!("Follow {network}"),
        Act::Unfollow => format!("Unfollow {network}"),
        Act::TurnOn => format!("Install updates from {network} automatically"),
        Act::TurnOff => format!("Install updates from {network} by hand"),
    }
}

/// What an op of release does to whom the network follows, none for one that does nothing to it.
pub async fn said(host: &Host, op: &[u8]) -> Option<String> {
    let op = abi::decode::<Op>(op).ok()?;
    let (act, link, channel) = match op {
        Op::Follow { link, channel, .. } => (Act::Follow, link, channel),
        Op::Unfollow { link, channel } => (Act::Unfollow, link, channel),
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
            true => (Act::TurnOn, link, channel),
            false => (Act::TurnOff, link, channel),
        },
        _ => return None,
    };
    let name = name(host, link).await;
    let name = name.unwrap_or_else(|_| format!("link {link}"));
    Some(words(act, &title(&name, &channel)))
}

pub async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
    let row = host.query(crosspond_contract::ask::Link { link }).await?;
    Ok(row.map_or_else(|| format!("link {link}"), |row| row.name))
}

async fn installer(host: &Host, program: String) -> Result<Option<Installer>, Error> {
    let asked = identity_contract::ask::OfProgram { program };
    let Some(account) = host.query(asked).await? else {
        return Ok(None);
    };
    let may = host.query(programs_contract::ask::MayUpdate { account });
    let may = known(may.await)?;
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
    let (follows, followable) = futures::join!(follows, followable);
    let (follows, followable) = (follows?, known(followable)?);
    let is_stable = |link: &LinkId| {
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, follow.channel.as_str()) == (*link, STABLE))
    };
    let followable_now = followable.iter().flatten().copied();
    let not_yet: Vec<LinkId> = followable_now.filter(|link| !is_stable(link)).collect();
    let not_yet = not_yet.into_iter().map(|link| async move {
        Ok::<_, Error>(Network {
            link,
            name: name(host, link).await?,
            followed: None,
        })
    });
    let followed = follows.into_iter().map(|follow| async move {
        let name = name(host, follow.link).await?;
        Ok::<_, Error>(Network::new(follow, name))
    });
    let (mut networks, followed) =
        futures::try_join!(try_join_all(not_yet), try_join_all(followed))?;
    networks.extend(followed);
    if networks.is_empty() {
        return Ok(None);
    }
    networks.sort_by_cached_key(|network| (network.title(), network.link));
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
