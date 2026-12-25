//! The network's own software as its pane shows it: how the network stands beside the newest, where
//! that comes from, the votes open for it, and what a press sends (README).
use programs_contract::NOTICE;
use schedule_view::Reader;
use valset_contract::protocol::Upgrade;
use valset_contract::{Motion, Op};
use view::block_clock::BlockClock;
use view::design::Tone;
use view::prelude::*;

use crate::by_vote::ByVote;
use crate::core::{self, Core, Stands};
use crate::releases::{self, Arrival, Files};
use crate::request::{self, Request};
use crate::turning::{First, Turning};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Software {
    pub core: Core,
    pub arrival: Option<Arrival>,
    pub voices: Vec<Vec<u8>>,
    pub needed: u64,
    /// None where the network's valset is from before it could ask.
    requests: Option<Vec<Request>>,
    height: u64,
}

impl Software {
    pub fn is_in(&self, vote: &ByVote) -> bool {
        let voters = vote.leading().map(|ballot| ballot.voters.as_slice());
        let voters = voters.unwrap_or_default();
        let holds_a_vote = !self.voices.is_empty();
        holds_a_vote && self.voices.iter().all(|voice| voters.contains(voice))
    }

    pub fn can_ask(&self) -> bool {
        self.requests.is_some()
    }

    pub fn request_for(&self, motion: &Motion) -> Option<&Request> {
        let motion = abi::encode(motion);
        let mut requests = self.requests.iter().flatten();
        requests.find(|request| request.motion == motion)
    }

    pub fn press(&self) -> Option<&ByVote> {
        self.core.turning.as_ref()?.press.as_ref()
    }

    pub fn asks(&self) -> Option<&ByVote> {
        self.core.update.as_ref().or(self.press())
    }

    pub fn by_command(&self, vote: &ByVote) -> Option<Upgrade> {
        vote.by_command(self.height + NOTICE * (self.needed + 1))
    }

    pub fn ask(&self) -> Option<Op> {
        let motion = self.asks()?.motion()?;
        let note = self.note_to_approve();
        Some(Op::Ask { motion, note })
    }

    fn note_to_approve(&self) -> String {
        let turning = self.core.turning.as_ref();
        match turning.and_then(|turning| turning.first.as_ref()) {
            Some(First::WentBack { who, why }) => format!(
                "This tries a version once more. {} tried it and went back: {why}",
                who.in_full()
            ),
            Some(First::Tries(who)) => format!(
                "This lets another computer try the new version first. {} went first and is not back.",
                who.in_full()
            ),
            Some(First::Waits) | None => self
                .arrival
                .as_ref()
                .map(|arrival| arrival.note.clone())
                .unwrap_or_default(),
        }
    }

    pub fn brings(&self) -> Vec<String> {
        let update = self.core.update.as_ref();
        let update = update.filter(|_| self.arrival.is_none());
        update.map(ByVote::binaries).unwrap_or_default()
    }

    pub fn takes(&self, motion: &[u8]) -> bool {
        let mut ballots = self.core.votes().flat_map(|vote| &vote.ballots);
        ballots.any(|ballot| ballot.motion == motion)
    }

    fn first_went_back(&self) -> bool {
        let first = self.core.turning.as_ref();
        let first = first.and_then(|turning| turning.first.as_ref());
        matches!(first, Some(First::WentBack { .. }))
    }

    pub fn state(&self) -> (&'static str, Option<Tone>) {
        if self.first_went_back() {
            return ("Update failed", Some(Tone::Danger));
        }
        let update = self.core.update.as_ref();
        let files = self.arrival.as_ref().map(|arrival| &arrival.files);
        match (&self.core.stands, files) {
            (Stands::Waits, Some(Files::OnTheWay)) => ("Fetching", None),
            (Stands::Waits, Some(Files::Failed(_))) => ("Update failed", Some(Tone::Danger)),
            (Stands::Waits, _) => match update.is_some_and(ByVote::waits_for_approval) {
                true => ("Needs approval", Some(Tone::Warning)),
                false => ("Update", Some(Tone::Warning)),
            },
            (Stands::Moving, _) => ("Updating", Some(Tone::Warning)),
            (Stands::Unbegun, _) => ("New rules waiting", None),
            (Stands::Elsewhere, _) => ("Not from here", None),
            (Stands::Unread(_) | Stands::Unrecorded, _) => ("Not checked", None),
            (Stands::Newest, _) => ("Up to date", None),
        }
    }

    pub fn note(&self) -> Option<&'static str> {
        let core = &self.core;
        match core.stands {
            Stands::Unbegun => Some("A vote begins them"),
            Stands::Moving => Some(on_the_way(core)),
            _ => None,
        }
    }
}

fn on_the_way(core: &Core) -> &'static str {
    let turning = core.turning.as_ref();
    match turning.and_then(|turning| turning.first.as_ref()) {
        Some(First::WentBack { .. }) => "The first one went back",
        Some(First::Waits | First::Tries(_)) => "One computer tries it first",
        None if core.begins.is_some() => "Its new rules begin soon",
        None if turning.is_some_and(Turning::goes_in_turns) => "The others follow",
        None => "Its computers restart into it",
    }
}

pub async fn read(host: Host, reader: Reader) -> Result<Software, Error> {
    let (clock, protocol, voices, cores) = futures::try_join!(
        BlockClock::read(&host),
        schedule_view::protocol(&host),
        schedule_view::voices(&host, &reader),
        releases::read(&host, reader.account),
    )?;
    let network_protocol = protocol.latest().map(|latest| latest.version);
    let (newest, arrival) = cores.newest_for(network_protocol);
    let height = clock.height;
    let (mut core, open, requests) = futures::try_join!(
        core::read(&host, height, &protocol, &voices, &newest),
        schedule_view::motions(&host),
        request::read(&host),
    )?;
    if requests.is_none() {
        core.asks_nobody();
    }
    for vote in core.votes_mut() {
        for waiting in &open.waiting {
            vote.takes(waiting);
        }
        vote.is_asked_by(requests.as_deref().unwrap_or_default());
        vote.read_another_voter(&host, &voices).await?;
    }
    let arrival = arrival.filter(|_| core.stands == Stands::Waits);
    Ok(Software {
        core,
        arrival,
        voices,
        needed: open.needed,
        requests,
        height,
    })
}
