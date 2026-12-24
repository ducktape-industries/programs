//! Whose updates this network takes: each network release can follow, how it is followed, the votes
//! open for that, and what a press on it sends (README).
use futures::future::try_join_all;
use release_contract::{Follow, LinkId, Op, STABLE};
use schedule_view::{Reader, Step, Way, known};
use serde::{Deserialize, Serialize};
use valset_contract::Motion;
use view::methods::NamedSubmit;
use view::prelude::*;

use crate::by_vote::Ballot;
use crate::channel::Sent;
use crate::releaser::Releaser;

pub const ID: &str = "updates-from";
pub const TITLE: &str = "Updates from";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Following {
    pub networks: Vec<Network>,
    pub way: Option<Way>,
    pub installer: Option<Installer>,
    pub needed: u64,
    pub releaser: Releaser,
    account: Option<u64>,
    voices: Vec<Vec<u8>>,
    bulks: bool,
    ballots: Vec<Ballot>,
}

/// release's own account, whether it asks to put new code under what runs, and whether it may.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installer {
    pub account: u64,
    pub asks: bool,
    pub may: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    pub link: LinkId,
    pub name: String,
    pub followed: Option<Followed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Followed {
    pub channel: String,
    pub stands: Stands,
    auto: bool,
    ring: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// What is left of an act for the reader to press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Goes,
    Voted,
    NotTheirs,
}

enum Part {
    Own(Op),
    Vote(Motion),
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
        let named = self.followed.iter().map(|followed| &followed.channel);
        let named = named.filter(|channel| *channel != STABLE);
        named.fold(self.name.clone(), |name, channel| {
            format!("{name}, {channel}")
        })
    }

    pub fn key(&self) -> String {
        match &self.followed {
            Some(followed) => format!("{}-{}", self.link, followed.channel),
            None => self.link.to_string(),
        }
    }

    fn sends(&self, link: LinkId, channel: &str) -> bool {
        let followed = self.followed.as_ref();
        self.link == link && followed.is_some_and(|followed| followed.channel == channel)
    }
}

impl Following {
    pub fn caption(&self) -> String {
        let followed = self.networks.iter();
        let followed = followed.filter(|network| network.followed.is_some());
        let named = followed.map(|network| match self.is_automatic(network) {
            true => format!("{}, automatic", network.title()),
            false => network.title(),
        });
        let named: Vec<String> = named.collect();
        match named.is_empty() {
            true => "no network yet".to_owned(),
            false => named.join(" · "),
        }
    }

    pub fn network(&self, link: LinkId, channel: &str) -> Option<&Network> {
        let mut networks = self.networks.iter();
        networks.find(|network| network.sends(link, channel))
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
        let Some(parts) = self.parts(network, act) else {
            return Press::NotTheirs;
        };
        let mut left = parts.iter().filter(|part| !self.is_in(part));
        match left.next() {
            Some(_) => Press::Goes,
            None => Press::Voted,
        }
    }

    pub fn votes(&self, network: &Network, act: Act) -> Option<u64> {
        let parts = self.parts(network, act)?;
        let votes = parts.iter().filter_map(|part| match part {
            Part::Own(_) => None,
            Part::Vote(motion) => Some(self.ballot(motion)),
        });
        let votes = votes.map(|ballot| ballot.map_or(0, |ballot| ballot.voters.len() as u64));
        let votes: Vec<u64> = votes.collect();
        let is_open = votes.iter().any(|votes| *votes > 0);
        votes.into_iter().min().filter(|_| is_open)
    }

    fn is_in(&self, part: &Part) -> bool {
        match part {
            Part::Own(_) => false,
            Part::Vote(motion) => self
                .ballot(motion)
                .is_some_and(|ballot| self.have_my_votes(ballot)),
        }
    }

    fn have_my_votes(&self, ballot: &Ballot) -> bool {
        let mut voices = self.voices.iter();
        voices.all(|voice| ballot.voters.contains(voice))
    }

    fn ballot(&self, motion: &Motion) -> Option<&Ballot> {
        let means = whoever_it_tells(motion);
        let is_for_it = |ballot: &&Ballot| {
            let open = abi::decode::<Motion>(&ballot.motion);
            open.is_ok_and(|open| whoever_it_tells(&open) == means)
        };
        let open = self.ballots.iter().filter(is_for_it);
        open.max_by_key(|ballot| ballot.voters.len())
    }

    fn parts(&self, network: &Network, act: Act) -> Option<Vec<Part>> {
        let way = self.way?;
        let part = |op: Op| match way {
            Way::Held => Part::Own(op),
            Way::Vote => Part::Vote(votes_for(release_contract::ROLE, abi::encode(&op))),
        };
        let link = network.link;
        let Some(followed) = &network.followed else {
            let follow = Op::Follow {
                link,
                channel: STABLE.to_owned(),
                auto: false,
                ring: self.account,
            };
            return (act == Act::Follow).then(|| vec![part(follow)]);
        };
        let channel = followed.channel.clone();
        let settings = |auto| Op::Settings {
            link,
            channel: channel.clone(),
            auto,
            ring: followed.ring.or(self.account),
        };
        match act {
            Act::Follow => None,
            Act::Unfollow => Some(vec![part(Op::Unfollow { link, channel })]),
            Act::TurnOff => Some(vec![part(settings(false))]),
            Act::TurnOn => {
                let installer = self.installer.as_ref()?;
                let lets_it = programs_contract::Op::LetUpdate {
                    account: installer.account,
                    may: true,
                };
                let lets_it = votes_for(abi::role::PROGRAMS, abi::encode(&lets_it));
                let lets_it = (!installer.may).then_some(lets_it);
                let sets_it = votes_for(release_contract::ROLE, abi::encode(&settings(true)));
                let has_asked = followed.auto && installer.asks;
                let sets_it = (!has_asked).then_some(sets_it);
                let has_a_vote = !self.voices.is_empty();
                let votes = sets_it.into_iter().chain(lets_it).map(Part::Vote);
                has_a_vote.then(|| votes.collect())
            }
        }
    }

    fn left(&self, network: &Network, act: Act) -> Vec<Part> {
        let parts = self.parts(network, act).unwrap_or_default().into_iter();
        let left = parts.filter_map(|part| {
            let Part::Vote(motion) = part else {
                return Some(part);
            };
            let Some(ballot) = self.ballot(&motion) else {
                return Some(Part::Vote(motion));
            };
            let joins = || abi::decode(&ballot.motion).ok().map(Part::Vote);
            (!self.have_my_votes(ballot)).then(joins).flatten()
        });
        left.collect()
    }
}

fn votes_for(role: &str, op: Vec<u8>) -> Motion {
    Motion::Role {
        role: role.to_owned(),
        op,
    }
}

fn whoever_it_tells(motion: &Motion) -> Motion {
    let release = match motion {
        Motion::Role { role, op } if role == release_contract::ROLE => abi::decode::<Op>(op),
        _ => return motion.clone(),
    };
    let Ok(mut op) = release else {
        return motion.clone();
    };
    if let Op::Follow { ring, .. } | Op::Settings { ring, .. } = &mut op {
        *ring = None;
    }
    votes_for(release_contract::ROLE, abi::encode(&op))
}

async fn name(host: &Host, link: LinkId) -> Result<String, Error> {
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

async fn ballots(host: &Host) -> Result<(u64, Vec<Ballot>), Error> {
    let (needed, open) = schedule_view::motions(host).await?;
    let ballots = open.into_iter().filter_map(|waiting| {
        let motion = waiting.motion.read()?;
        let Motion::Role { role, .. } = &motion else {
            return None;
        };
        let is_about_it = [release_contract::ROLE, abi::role::PROGRAMS].contains(&role.as_str());
        is_about_it.then(|| Ballot {
            motion: abi::encode(&motion),
            voters: waiting.voters,
        })
    });
    Ok((needed, ballots.collect()))
}

pub async fn read(
    host: Host,
    reader: Reader,
    height: u64,
    sent: Sent,
) -> Result<Option<Following>, Error> {
    let host = &host;
    let Sent {
        releaser, follows, ..
    } = sent;
    let followable = releaser.all(host, |page| release_contract::ask::Followable { page });
    let followable = known(followable.await)?;
    let is_stable = |link: &LinkId| {
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, follow.channel.as_str()) == (*link, STABLE))
    };
    let not_yet: Vec<LinkId> = followable.iter().flatten().copied().collect();
    let not_yet = not_yet.into_iter().filter(|link| !is_stable(link));
    let not_yet = not_yet.map(|link| async move {
        Ok::<_, Error>(Network {
            link,
            name: name(host, link).await?,
            followed: None,
        })
    });
    let mut networks = try_join_all(not_yet).await?;
    let followed = follows.into_iter().map(|follow| async move {
        let name = name(host, follow.link).await?;
        Ok::<_, Error>(Network::new(follow, name))
    });
    networks.extend(try_join_all(followed).await?);
    if networks.is_empty() {
        return Ok(None);
    }
    networks.sort_by_cached_key(|network| (network.title(), network.link));
    let is_held = schedule_view::holds_name(host, &reader, &releaser.program).await?;
    let installer = match followable.is_some() {
        true => installer(host, releaser.program.clone()).await?,
        false => None,
    };
    let (needed, ballots) = ballots(host).await?;
    let voices = schedule_view::voices(host, &reader).await?;
    let protocol = schedule_view::protocol(host).await?;
    Ok(Some(Following {
        networks,
        way: match (is_held, voices.is_empty()) {
            (true, _) => Some(Way::Held),
            (false, false) => Some(Way::Vote),
            (false, true) => None,
        },
        installer,
        needed,
        releaser,
        account: reader.account,
        voices,
        bulks: protocol.bulks(height),
        ballots,
    }))
}

pub async fn send(
    host: Host,
    following: Following,
    network: Network,
    act: Act,
) -> Result<Vec<String>, Error> {
    let parts = following.left(&network, act);
    let goes_as_one = following.bulks && parts.len() > 1;
    if goes_as_one {
        let steps = parts.into_iter().map(|part| match part {
            Part::Own(op) => {
                let told = following.releaser.call(&op);
                Step::Own(schedule_view::step(&told.target, told.body))
            }
            Part::Vote(motion) => Step::Vote(motion),
        });
        let sent = schedule_view::send_whole(&host, steps.collect(), Vec::new()).await;
        let undone = sent.err().into_iter();
        let said = undone.flat_map(|undone| {
            let untaken = undone.untaken.into_iter().map(|(_, why)| why);
            [undone.why].into_iter().chain(untaken)
        });
        return Ok(said.collect());
    }
    for part in parts {
        let refused = match part {
            Part::Own(op) => {
                let told = following.releaser.call(&op);
                design::failure(&host.ask::<NamedSubmit>(told).await)
            }
            Part::Vote(motion) => schedule_view::cast(&host, motion).await.err(),
        };
        if let Some(why) = refused {
            return Ok(vec![why]);
        }
    }
    Ok(Vec::new())
}
