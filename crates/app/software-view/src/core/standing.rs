//! How the network stands beside the newest version of its own core: what the connected node or a
//! followed network offers, what the validators voted, and what each computer says it runs (README).
use std::collections::BTreeSet;

use abi::version::Version;
use node_wire::tells;
use schedule_view::{Rules, code_id};
use validators_role::protocol::{Activation, Binary, Platform, Turns};
use validators_role::{Open, Runs, WhichComputers};
use view::host;
use view::methods::refusal;
use view::prelude::*;
use vote_view::who::{self, Who};

use super::goes::{ByVote, Goes};
use super::turning::{self, Turning};

/// The newest core this page knows of, or why its node could read none: the key of the node that
/// answered, the newest protocol version it `executes` itself, and the binaries a vote would name, none
/// where nothing is newer than that node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Newest {
    pub node: Vec<u8>,
    pub executes: u64,
    pub commit: Option<abi::BlobId>,
    pub platforms: Vec<Platform>,
    pub source: Option<Vec<u8>>,
    pub unread: Option<Unread>,
}

impl Newest {
    /// Whether the node is known to offer a core without `file`.
    pub fn is_without(&self, file: &str) -> bool {
        let platforms = self.platforms.iter();
        let mut files = platforms.flat_map(|platform| [&platform.node, &platform.halo]);
        self.unread.is_none() && !files.any(|binary| code_id(&binary.blob) == file)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The app or its node is from before it could tell, so asking again answers the same.
    TooOld,
    /// The node does not tell this reader.
    Untold,
    Refused(String),
}

/// A computer of the network, and what it says it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub who: Who,
    pub validates: bool,
    /// The commit it says it runs, short.
    pub runs: Option<String>,
    pub turn: Turn,
}

/// Where a computer is beside the newest version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Updated,
    Restarting,
    Behind,
    /// It says nothing, or no newest version is known.
    Untold,
}

pub fn short(commit: &abi::BlobId) -> String {
    design::short_hex(&abi::hex(commit.digest()))
}

pub fn updated(computers: &[Computer]) -> usize {
    let is_updated = |computer: &&Computer| computer.turn == Turn::Updated;
    computers.iter().filter(is_updated).count()
}

/// `nodes` keep the network. `halos` are the computers that run apps for it and keep no copy of it, so
/// their halo is a program of its own there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub stands: Stands,
    pub nodes: Vec<Computer>,
    pub halos: Vec<Computer>,
    /// The block a version already decided begins at.
    pub begins: Option<u64>,
    pub turning: Option<Turning>,
    pub by_each: Option<ByVote>,
    pub update: Option<ByVote>,
}

impl Standing {
    fn bare(stands: Stands) -> Self {
        Self {
            stands,
            nodes: Vec::new(),
            halos: Vec::new(),
            begins: None,
            turning: None,
            by_each: None,
            update: None,
        }
    }

    /// Where the computers stand on a network that votes on none of it.
    pub fn by_each_owner(self) -> Self {
        Self {
            nodes: self.nodes,
            halos: self.halos,
            ..Self::bare(Stands::ByEachOwner)
        }
    }

    pub fn votes_mut(&mut self) -> impl Iterator<Item = &mut ByVote> {
        let press = self.turning.as_mut();
        let press = press.and_then(|turning| turning.press.as_mut());
        let update = self.update.as_mut();
        update.into_iter().chain(press).chain(self.by_each.as_mut())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Newest,
    /// Nodes execute a newer protocol version than the one the network runs, which begins by a vote.
    Unbegun,
    Waits,
    Moving,
    /// The network is older than its nodes can say, and no press on this page can take it further.
    Elsewhere,
    /// The validators here vote on no core: whoever runs a computer updates it themselves.
    ByEachOwner,
    /// The network recorded no protocol, so there is nothing to vote beside.
    Unrecorded,
    Unread(Unread),
}

pub async fn newest(host: &Host) -> Newest {
    let unread = |why: Unread| Newest {
        unread: Some(why),
        ..Newest::default()
    };
    match host.ask::<Tells<tells::Core>>(()).await {
        Ok(offer) => Newest {
            source: source(host, offer.commit).await,
            node: offer.node,
            executes: offer.executes,
            commit: offer.commit,
            platforms: as_a_vote_names_them(offer.platforms),
            unread: None,
        },
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => unread(Unread::TooOld),
        Err(refused) if host::stands(&refused) => unread(Unread::Untold),
        Err(refused) => unread(Unread::Refused(design::sentence(&refused))),
    }
}

async fn source(host: &Host, commit: Option<abi::BlobId>) -> Option<Vec<u8>> {
    let told = host.ask::<Tells<tells::CoreSource>>(()).await.ok()?;
    let source = told.source?;
    let is_of_it = commit == Some(source.read()?.commit);
    is_of_it.then(|| source.into_bytes())
}

fn as_a_vote_names_them(offered: Vec<node_wire::CorePlatform>) -> Vec<Platform> {
    let binary = |node_wire::CoreBinary { blob, len }| Binary { blob, len };
    let platform = |platform: node_wire::CorePlatform| Platform {
        name: platform.name,
        node: binary(platform.node),
        halo: binary(platform.halo),
    };
    offered.into_iter().map(platform).collect()
}

async fn halos(host: &Host) -> Result<Vec<halo_role::Computer>, Error> {
    let (mut halos, mut after) = (Vec::new(), None);
    loop {
        let asked = halo_role::ask::Computers {
            which: halo_role::Which::All,
            after,
            limit: None,
        };
        let (page, next) = host.query(asked).await?;
        halos.extend(page.iter().filter_map(Open::read));
        match next {
            Some(next) => after = Some(next),
            None => return Ok(halos),
        }
    }
}

/// A computer by its key, beside the newest version.
struct Beside {
    key: Vec<u8>,
    validates: bool,
    runs: Option<Runs>,
    turn: Turn,
}

pub async fn read(
    host: &Host,
    rules: &Rules,
    voices: &[Vec<u8>],
    newest: &Newest,
) -> Result<Standing, Error> {
    let Some((founding, decided)) = rules.founding().zip(rules.decided()) else {
        return Ok(Standing::bare(Stands::Unrecorded));
    };
    let settings = rules.settings();
    let members = host.query_all(|page| validators_role::ask::Computers {
        of: WhichComputers::All,
        page,
    });
    let (members, halos) = futures::try_join!(members, halos(host))?;
    let members = members.iter().filter_map(Open::read);
    let members: Vec<_> = members.filter(|member| member.is_a_member()).collect();
    let says = |runs: &Option<Open<Runs>>| runs.as_ref().and_then(Open::read);
    let turns = settings.turns.as_ref().and_then(Open::read);
    let away = turns.iter().flat_map(|turns| &turns.away);
    let away: BTreeSet<Vec<u8>> = away.map(|away| away.key.clone()).collect();
    let voted = settings.core.as_ref();
    let due = Due {
        newest,
        voted: voted.map(|core| core.platforms.as_slice()),
    };
    let validators = members.iter().filter(|member| member.validates());
    let network = settings.decisions.map(|decisions| Network {
        due,
        decided,
        next_begin: rules.next_begin(),
        nodes_tell: rules.in_force().reaches(Version::Running as u64),
        decisions,
        epoch_length: founding.epoch_length,
        validators: validators.map(|member| says(&member.runs)).collect(),
    });
    let standing = match network {
        Some(network) => network.standing(host, voices, turns).await?,
        None => Standing::bare(Stands::ByEachOwner),
    };
    let is_on_its_way = standing.stands == Stands::Moving;
    let nodes = members.iter().map(|member| {
        let runs = says(&member.runs);
        let is_away = is_on_its_way && away.contains(&member.key);
        let turn = match (is_away, &runs) {
            (true, _) => Turn::Restarting,
            (false, Some(runs)) => due.turn(runs, Part::Node),
            (false, None) => Turn::Untold,
        };
        Beside {
            key: member.key.clone(),
            validates: member.validates(),
            runs,
            turn,
        }
    });
    let is_no_member = |halo: &&halo_role::Computer| {
        let mut members = members.iter();
        !members.any(|member| member.key == halo.key)
    };
    let apart = halos.iter().filter(is_no_member);
    let apart = apart.filter_map(|halo| {
        halo.runs.as_ref()?;
        let runs = says(&halo.runs);
        let turn = runs.as_ref();
        Some(Beside {
            key: halo.key.clone(),
            validates: false,
            turn: turn.map_or(Turn::Untold, |runs| due.turn(runs, Part::Halo)),
            runs,
        })
    });
    let mut nodes = named(host, nodes.collect()).await?;
    nodes.sort_by_key(|computer| !computer.validates);
    Ok(Standing {
        nodes,
        halos: named(host, apart.collect()).await?,
        ..standing
    })
}

async fn named(host: &Host, computers: Vec<Beside>) -> Result<Vec<Computer>, Error> {
    let keys = computers.iter().map(|computer| computer.key.clone());
    let who = who::read_all(host, &Vec::from_iter(keys)).await?;
    let named = computers.into_iter().zip(who).map(|(computer, who)| {
        let commit = computer.runs.and_then(|runs| runs.commit);
        Computer {
            who,
            validates: computer.validates,
            runs: commit.as_ref().map(short),
            turn: computer.turn,
        }
    });
    Ok(named.collect())
}

/// Which binary of a platform a computer runs: a node holds the halo's code in its own process.
#[derive(Clone, Copy)]
enum Part {
    Node,
    Halo,
}

/// What a computer is held beside: the newest core known here, else the one voted for.
#[derive(Clone, Copy)]
struct Due<'a> {
    newest: &'a Newest,
    voted: Option<&'a [Platform]>,
}

impl<'a> Due<'a> {
    fn offered(self) -> Option<&'a [Platform]> {
        Some(self.newest.platforms.as_slice()).filter(|platforms| !platforms.is_empty())
    }

    fn known(self) -> Option<&'a [Platform]> {
        self.offered().or(self.voted)
    }

    fn is_on_it(self, runs: &Runs, part: Part) -> bool {
        let platforms = self.known().unwrap_or_default();
        let is_the_voted_one = platforms.iter().any(|platform| {
            let binary = match part {
                Part::Node => &platform.node,
                Part::Halo => &platform.halo,
            };
            runs.core == Some(binary.blob)
        });
        let is_the_same_build = runs.commit.is_some() && runs.commit == self.newest.commit;
        is_the_voted_one || is_the_same_build
    }

    fn turn(self, runs: &Runs, part: Part) -> Turn {
        let says_nothing_of_it =
            runs.commit.is_none() & runs.core.is_none() & runs.went_back.0.is_none();
        match (part, self.known(), self.is_on_it(runs, part)) {
            (_, None, _) => Turn::Untold,
            (_, Some(_), true) => Turn::Updated,
            (Part::Halo, Some(_), false) if says_nothing_of_it => Turn::Untold,
            (_, Some(_), false) => Turn::Behind,
        }
    }
}

struct Network<'a> {
    due: Due<'a>,
    decided: Activation,
    next_begin: Option<u64>,
    /// Whether each node says on chain what it runs, so the network itself judges a new version.
    nodes_tell: bool,
    decisions: u64,
    epoch_length: u64,
    validators: Vec<Option<Runs>>,
}

impl Network<'_> {
    /// How the network stands, with none of its computers named.
    async fn standing(
        &self,
        host: &Host,
        voices: &[Vec<u8>],
        turns: Option<Turns>,
    ) -> Result<Standing, Error> {
        let (stands, goes) = self.stands(voices);
        let is_the_first_jump = matches!(goes, Some(Goes::Version { .. }));
        let (stands, goes, by_each) = match is_the_first_jump {
            true => (Stands::Unbegun, None, goes.map(ByVote::new)),
            false => (stands, goes, None),
        };
        let turning = match by_each {
            Some(_) => None,
            None => self.turning(host, &stands, turns).await?,
        };
        Ok(Standing {
            begins: self.next_begin,
            turning,
            by_each,
            update: goes.map(ByVote::new),
            ..Standing::bare(stands)
        })
    }

    fn all(&self, is: impl Fn(&Runs) -> bool) -> bool {
        self.validators
            .iter()
            .all(|told| told.as_ref().is_some_and(&is))
    }

    fn stands(&self, voices: &[Vec<u8>]) -> (Stands, Option<Goes>) {
        if self.next_begin.is_some() {
            return (Stands::Moving, None);
        }
        if let Some(why) = &self.due.newest.unread {
            return (Stands::Unread(why.clone()), None);
        }
        if !self.nodes_tell {
            return self.first_jump(voices);
        }
        let all_on_it = self.all(|runs| self.due.is_on_it(runs, Part::Node));
        match (self.due.offered(), self.due.voted) {
            (None, None) => (self.on_the_newest(), None),
            (None, Some(_)) if all_on_it => (self.on_the_newest(), None),
            (None, Some(_)) => (Stands::Moving, None),
            (Some(offered), Some(voted)) if offered == voted => match all_on_it {
                true => (self.on_the_newest(), None),
                false => (Stands::Moving, None),
            },
            (Some(_), None) if all_on_it => (self.on_the_newest(), None),
            (Some(offered), _) => self.takes(offered),
        }
    }

    fn next(&self) -> Option<u64> {
        let mut executes: Vec<u64> = self
            .validators
            .iter()
            .map(|told| told.as_ref().map_or(0, |told| told.protocol))
            .collect();
        executes.sort_unstable();
        let spare = executes.len().checked_sub(1)? / 3;
        Some(executes[spare]).filter(|next| *next > self.decided.version)
    }

    async fn turning(
        &self,
        host: &Host,
        stands: &Stands,
        turns: Option<Turns>,
    ) -> Result<Option<Turning>, Error> {
        let is_decided = matches!(stands, Stands::Unbegun | Stands::Moving);
        let is_under_way = is_decided && self.next_begin.is_none();
        if !is_under_way {
            return Ok(None);
        }
        let mut turning = Turning::default();
        if let (Stands::Moving, Some(turns)) = (stands, turns) {
            turning = turning::read(host, &turns, self.validators.len() as u64).await?;
            let voted = self.due.voted.unwrap_or_default();
            turning.press = turning::again(&turning, &turns, self.decisions, voted);
        }
        if let Some(next) = self.next().filter(|_| turning.first.is_none()) {
            turning.press = Some(ByVote::new(self.begins(next)));
        }
        Ok(Some(turning))
    }

    fn begins(&self, next: u64) -> Goes {
        Goes::Version {
            runs: self.decided.version,
            since: self.decided.from,
            next,
            epoch_length: self.epoch_length,
            vouched: !self.nodes_tell,
        }
    }

    fn on_the_newest(&self) -> Stands {
        match self.next().is_some() {
            true => Stands::Unbegun,
            false => Stands::Newest,
        }
    }

    fn takes(&self, offered: &[Platform]) -> (Stands, Option<Goes>) {
        let goes = Goes::Core {
            previous: self.decisions,
            platforms: offered.to_vec(),
            source: self.due.newest.source.clone(),
        };
        (Stands::Waits, Some(goes))
    }

    fn first_jump(&self, voices: &[Vec<u8>]) -> (Stands, Option<Goes>) {
        let newest = self.due.newest;
        let is_the_readers = voices.contains(&newest.node);
        let runs_newer = newest.executes > self.decided.version;
        match is_the_readers && runs_newer {
            true => (Stands::Waits, Some(self.begins(newest.executes))),
            false => (Stands::Elsewhere, None),
        }
    }
}
