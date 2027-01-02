//! The network's own core as Software shows it: how the network stands beside the newest, where that
//! comes from, the votes open for it, and what a press asks for (README).
use schedule_view::Reader;
use validators_role::CoreUpdate;
use view::block_clock::BlockClock;
use view::design::Tone;
use view::prelude::*;
use vote_view::open::{self, Vote};

use crate::asking::Ask;

pub mod goes;
pub mod releases;
pub mod standing;
pub mod turning;

use goes::{ByVote, Command};
use releases::{Arrival, Files};
use standing::{Computer, Standing, Stands, Turn, short, updated};
use turning::First;

/// The least time for each vote a command asks for, counted from when the command is copied.
const TO_VOTE_MS: u64 = 3 * 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Core {
    pub standing: Standing,
    pub arrival: Option<Arrival>,
    /// The commit of the newest core the connected node offers, short, where it can tell.
    pub offers: Option<String>,
    pub voices: Vec<Vec<u8>>,
    pub needed: u64,
    clock: BlockClock,
}

impl Core {
    pub fn press(&self) -> Option<&ByVote> {
        self.standing.turning.as_ref()?.press.as_ref()
    }

    pub fn asks(&self) -> Option<&ByVote> {
        self.standing.update.as_ref().or(self.press())
    }

    /// The open vote that brings what the network waits for here.
    pub fn vote(&self) -> Option<&Vote> {
        self.asks()?.leading()
    }

    /// The open votes for another core than the one the network waits for here.
    pub fn other_votes(&self) -> &[Vote] {
        self.asks().map_or(&[], |asks| &asks.others)
    }

    /// What each validator votes for from its own computer once the network is at block `now`.
    pub fn by_command(&self, now: u64) -> Option<Command> {
        let each = TO_VOTE_MS.div_ceil(self.clock.block_ms.max(1));
        let to_vote = each * self.needed.max(1);
        let by_each = self.standing.by_each.as_ref()?;
        by_each.by_command(now.max(self.clock.height), to_vote)
    }

    fn is_here(&self) -> bool {
        self.arrival.as_ref().is_none_or(Arrival::is_here)
    }

    /// The core to put to a vote: a newer one whose files are here and which no open vote brings yet.
    pub fn update(&self) -> Option<CoreUpdate> {
        let update = self.standing.update.as_ref();
        let update = update.filter(|update| self.is_here() && update.leading().is_none());
        update?.goes.core()
    }

    pub fn ask(&self) -> Option<Ask> {
        let motion = self.asks()?.goes.opens()?;
        Some(Ask {
            brings: self.brings(),
            ..Ask::of(motion, self.note())
        })
    }

    fn first(&self) -> Option<&First> {
        self.standing.turning.as_ref()?.first.as_ref()
    }

    fn note(&self) -> String {
        match self.first() {
            Some(First::WentBack { who, why }) => {
                say!(this_tries_version_once_more, who = who.in_full(), why)
            }
            Some(First::Tries(who)) => say!(this_lets_another_computer_try, who = who.in_full()),
            Some(First::Waits) | None => self.what_it_brings(),
        }
    }

    pub fn what_it_brings(&self) -> String {
        let arrival = self.arrival.as_ref();
        arrival
            .map(|arrival| arrival.note.clone())
            .unwrap_or_default()
    }

    /// The files a vote for it needs that only the connected node has.
    pub fn brings(&self) -> Vec<String> {
        let update = self.standing.update.as_ref();
        let update = update.filter(|_| self.arrival.is_none());
        update.map(ByVote::binaries).unwrap_or_default()
    }

    /// The commit most of the computers that say one run.
    pub fn runs(&self) -> Option<&str> {
        let nodes = self.standing.nodes.iter();
        let said: Vec<&str> = nodes.filter_map(|node| node.runs.as_deref()).collect();
        let count = |commit: &str| said.iter().filter(|said| **said == commit).count();
        said.iter().copied().max_by_key(|commit| count(commit))
    }

    fn how_far(&self, computers: &[Computer]) -> String {
        say!(
            computers_of_all_updated,
            computers = updated(computers),
            all = computers.len()
        )
    }

    /// How the core stands on `computers`, the nodes or the halos apart from them.
    pub fn state(&self, computers: &[Computer]) -> (String, Tone) {
        if matches!(self.first(), Some(First::WentBack { .. })) {
            return (say!(update_failed).to_owned(), Tone::Danger);
        }
        let files = self.arrival.as_ref().map(|arrival| &arrival.files);
        let is_behind = updated(computers) < computers.len();
        let are_all_updated = !computers.is_empty() && !is_behind;
        let has_one_behind = computers.iter().any(|each| each.turn == Turn::Behind);
        let (word, tone) = match (&self.standing.stands, files) {
            (Stands::Waits, Some(Files::OnTheWay)) => (say!(fetching), Tone::Quiet),
            (Stands::Waits, Some(Files::Failed(_))) => (say!(update_failed), Tone::Danger),
            (Stands::Waits, _) if self.vote().is_some() => (say!(in_vote), Tone::Warning),
            (Stands::Waits, _) => (say!(new_version), Tone::Warning),
            (Stands::Moving, _) if is_behind => return (self.how_far(computers), Tone::Warning),
            (Stands::Moving, _) => (say!(updating), Tone::Warning),
            (Stands::Unbegun, _) => (say!(new_rules_waiting), Tone::Quiet),
            (Stands::Elsewhere, _) => (say!(not_from_here), Tone::Quiet),
            (Stands::Newest | Stands::ByEachOwner, _) if has_one_behind => {
                return (self.how_far(computers), Tone::Quiet);
            }
            (Stands::Newest, _) => (say!(up_to_date), Tone::Quiet),
            (Stands::ByEachOwner, _) if are_all_updated => (say!(up_to_date), Tone::Quiet),
            (Stands::Unread(_) | Stands::Unrecorded | Stands::ByEachOwner, _) => {
                (say!(not_checked), Tone::Quiet)
            }
        };
        (word.to_owned(), tone)
    }

    pub fn has_news(&self) -> bool {
        self.standing.stands == Stands::Waits
    }
}

pub async fn read(host: Host, reader: Reader) -> Result<Core, Error> {
    let (rules, voices, cores) = futures::try_join!(
        schedule_view::rules(&host),
        schedule_view::voices(&host, &reader),
        releases::read(&host, reader.account),
    )?;
    let (newest, arrival) = cores.newest_for(rules.decided());
    let (mut standing, open) = futures::try_join!(
        standing::read(&host, &rules, &voices, &newest),
        open::read(&host, reader.account),
    )?;
    let is_recorded = standing.stands != Stands::Unrecorded;
    if is_recorded && !open.asks {
        standing = standing.by_each_owner();
    }
    for by_vote in standing.votes_mut() {
        for vote in &open.votes {
            by_vote.takes(vote);
        }
        by_vote.read_another_voter(&host, &voices).await?;
    }
    let arrival = arrival.filter(|_| standing.stands == Stands::Waits);
    Ok(Core {
        standing,
        arrival,
        offers: newest.commit.as_ref().map(short),
        voices,
        needed: open.needed,
        clock: rules.clock(),
    })
}
