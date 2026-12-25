//! Every word the view shows more than once or that tests read back: the reads' states, the list's
//! and panes' heads, the pulse, the epoch, the vote's labels and captions, and why cells are empty.
//! What a motion does in words is `voting.rs`'s, a validator's status word `row.rs`'s.
use programs_contract::Pending as Scheduled;
use view::accounts::{Names, Principal};
use view::methods::Description;
use view::methods::traffic::{PeerObservation, PeerPath};
use view::prelude::*;

use crate::Unheard;
use crate::queries::{Schedule, Waiting};
use crate::voting::Voting;

pub(crate) const NODES: &str = "Nodes";
pub(crate) const NO_VALUE: &str = "—";
pub(crate) const READING_STATUS: &str = "Reading node status";
pub(crate) const READING_MEMBERS: &str = "Reading the members";
pub(crate) const READING_HISTORY: &str = "Reading block history";
pub(crate) const READING_STORAGE: &str = "Reading storage";
pub(crate) const NO_MEMBERS: &str = "No members";
pub(crate) const NO_MEMBERS_WHY: &str = "The validator set of this network is empty.";
pub(crate) const NOT_A_MEMBER: &str = "This key is no longer a member of the network.";
pub(crate) const NETWORK: &str = "Network";
pub(crate) const HEIGHT: &str = "Height";
pub(crate) const BLOCK_TIME: &str = "Block time";
pub(crate) const CADENCE: &str = "the network's cadence";
pub(crate) const TRANSACTIONS: &str = "Transactions";
pub(crate) const HISTORY: &str = "History";
pub(crate) const VALIDATORS: &str = "Validators";
pub(crate) const VALIDATOR: &str = "Validator";
pub(crate) const RESIDENTS: &str = "Residents";
pub(crate) const RESIDENT: &str = "Resident";
pub(crate) const IN_SYNC: &str = "in sync";
pub(crate) const THIS_NODE: &str = "this node";
pub(crate) const DOESNT_PROPOSE: &str = "Doesn't propose";
pub(crate) const SIGNED: &str = "Signed";
pub(crate) const PATH: &str = "Path";
pub(crate) const OUT: &str = "Out";
pub(crate) const IN: &str = "In";
pub(crate) const DISK: &str = "Disk";
pub(crate) const STORAGE: &str = "Storage";
pub(crate) const BLOB_STORE: &str = "Blob store";
pub(crate) const PROGRAM_STATE: &str = "Program state";
pub(crate) const GROWTH: &str = "Growth";
pub(crate) const ELSEWHERE: &str = "A node reports its disk and history only to a client connected to it: this pane shows what the connected node hears of this one.";
pub(crate) const NOTHING_RETAINED: &str =
    "No retained facts in this window. Nothing is measured as zero.";
pub(crate) const CHART_NOTE: &str =
    "Shaded columns: no measurement. Pointing at a block picks it on every chart.";
pub(crate) const NO_NETWORK: &str =
    "This node doesn't report its validators' votes. Update the node.";
pub(crate) const NOT_VOTING: &str =
    "This node isn't voting right now, so it can't see the validators' votes.";

pub(crate) const MOTIONS: &str = "Motions";
pub(crate) const WAITING: &str = "waiting for votes";
pub(crate) const UNREAD_MOTION: &str = "A vote this screen can't read";
pub(crate) const READING_MOTIONS: &str = "Reading the motions";
pub(crate) const NO_MOTION: &str = "No motion waits for votes.";
pub(crate) const VOTE: &str = "Vote";
pub(crate) const SCHEDULED: &str = "Scheduled changes";
pub(crate) const READING_SCHEDULE: &str = "Reading the schedule";
pub(crate) const NO_CHANGE: &str = "No change is scheduled.";
pub(crate) const PROPOSE_CANCEL: &str = "Propose cancel";
pub(crate) const WEB: &str = "Web access";
pub(crate) const READING_WEB: &str = "Reading web access";
pub(crate) const ON: &str = "On";
pub(crate) const OFF: &str = "Off";
pub(crate) const WEB_IS_ON: &str = "Agents here can open public web addresses.";
pub(crate) const WEB_IS_OFF: &str = "Agents here can’t open public web addresses.";
pub(crate) const NEEDS_NODE: &str = "Needs a node";
pub(crate) const WEB_NEEDS_NODE: &str = "Web access is on, but no node here answers for it yet.";
pub(crate) const WEB_NEEDS_UPDATE: &str = "egress, which opens web addresses for agents here, is too old for this. Update it in Apps first.";
pub(crate) const WEB_PAGE_TOO_OLD: &str = "egress asks for something this page is too old to name, so it can’t be turned on from here. Update Nodes in Apps first.";
pub(crate) const TURN_ON: &str = "Turn on";
pub(crate) const TURN_OFF: &str = "Turn off";
pub(crate) const WEB_TURNS_ON: &str = "Turn web access on: agents here can open public web addresses, through every node that runs egress with the web permission, other people’s computers among them";
pub(crate) const WEB_TURNS_OFF: &str = "Turn web access off: agents here can’t open public web addresses. Services someone registered still reach the web; taking a node’s web permission away stops them on that node";
pub(crate) const WEB_SERVICES: &str = "Services someone registered still reach the web; taking a node’s web permission away stops them on that node.";
pub(crate) const WEB_COMPUTERS: &str =
    "Commands an agent runs on a computer still reach the web through that computer.";
pub(crate) const WEB_AGENTS: &str =
    "An agent’s own web search is separate: open the agent in Agents, then Setup, Server tools.";
pub(crate) const CHANGE_ELSEWHERE: &str = "Change a program in Explorer, Programs.";
pub(crate) const ENACTS_NOW: &str =
    "Your vote reaches the quorum: this happens now, and a vote can't be taken back.";
pub(crate) const VOTE_AND_ENACT: &str = "Vote and enact";
pub(crate) const NOT_NOW: &str = "Not now";
pub(crate) const DISMISS: &str = "Dismiss";

pub(crate) const READING_STORAGES: &str = "Reading where files are kept";
pub(crate) const STOWAGE_READ: &str = "what this node let go of";
pub(crate) const NO_STORAGES: &str = "This network has none: every validator keeps every file.";
pub(crate) const A_STORAGE: &str = "A storage keeps the contents of files, so a validator needs only a small disk. It can be a bucket such as R2 or S3, a folder on another computer, or any other kind someone has made.";
pub(crate) const VOTERS_ADD: &str =
    "A storage is added by the validators' vote. You hold none here.";
pub(crate) const ADD_STORAGE: &str = "Add storage";
pub(crate) const ADD_ANOTHER: &str = "Add another";
pub(crate) const IN_STORAGE: &str = "In storage";
pub(crate) const OFF_THIS_NODE: &str = "off this node's disk";
pub(crate) const NOT_MOVED: &str = "Not moved yet";
pub(crate) const STILL_HERE: &str = "still on this node";
pub(crate) const BACK_HERE: &str = "Back on this node";
pub(crate) const ONLY_IN_STORAGE: &str = "Only in storage";
pub(crate) const ON_THIS_NODE: &str = "On this node";
pub(crate) const MOVED: &str = "Files moved off this node";
pub(crate) const COUNTING: &str =
    "Older files are still being looked at, so these numbers still grow.";
pub(crate) const WORKS_MEANWHILE: &str = "Everything works as usual meanwhile.";
pub(crate) const TAKING: &str = "Taking files";
pub(crate) const GIVING: &str = "Giving files back";
pub(crate) const FULL: &str = "Has every file";
pub(crate) const STOPPED: &str = "Stopped";
pub(crate) const GATHERING: &str = "Vote gathering";
pub(crate) const NOTHING_MOVES: &str = "No file moves until the vote passes.";
pub(crate) const ONCE: &str = "Validators delete a file once";
pub(crate) const NEVER: &str = "Validators keep every file";
pub(crate) const ONE_ONLY: &str =
    "With one storage, losing it loses the older files. You can add a second later.";
pub(crate) const NAME: &str = "Name";
pub(crate) const KIND: &str = "Kind";
pub(crate) const RUNS_ON: &str = "Runs on";
pub(crate) const HAS: &str = "Has";
pub(crate) const LACKS: &str = "Lacks";
pub(crate) const SEARCH: &str = "Search";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const SAVE: &str = "Save";
pub(crate) const CHANGE_SETTINGS: &str = "Change settings";
pub(crate) const TRY_AGAIN: &str = "Try again";
pub(crate) const TAKE_OUT: &str = "Take out";
pub(crate) const TAKE_OUT_ANYWAY: &str = "Take out anyway";
pub(crate) const BRING_BACK: &str = "Bring back";
pub(crate) const BRING_BACK_ASKED: &str = "Keep every file on validators again?";
pub(crate) const TRYING: &str =
    "The node is trying it: it writes, reads and deletes one file there.";
pub(crate) const VOTING_IT_IN: &str = "The place works. Voting it onto the list.";
pub(crate) const KEPT_SECRET: &str = "Stays as it was unless you fill it in again.";
pub(crate) const FREES_NOTHING: &str =
    "This one takes the disk of a validator, so that validator frees none of it.";
pub(crate) const NO_KIND: &str = "No app here runs a storage yet. Add one in Apps, then come back.";
pub(crate) const READING_KINDS: &str = "Reading the kinds of storage";
pub(crate) const NO_NODE_FOR_IT: &str =
    "None of your nodes can run it. A storage runs on a node you own, one of each kind on a node.";
pub(crate) const NAME_IT: &str = "Give it a name.";
pub(crate) const UNREAD_PLACE: &str =
    "The node found something this page is too old to read. Update Nodes and try again.";
pub(crate) const UNHEARD_PLACE: &str =
    "The node stopped answering before it said whether the place works.";
pub(crate) const TAKING_BACK: &str = "taking back a storage that was not added";
pub(crate) const STAYS_THERE: &str = "What it has stays there as it is.";
pub(crate) const OPENS_MEANWHILE: &str =
    "Files open as usual meanwhile, and the storage can be taken out once all of them are back.";

pub(crate) fn only_listed(why: &str) -> String {
    format!("The storage was voted for. When validators delete a file stays as it was. {why}")
}

pub(crate) fn once(copies: u32) -> String {
    match copies {
        0 => "Never, validators keep every file".to_owned(),
        1 => "1 storage has it".to_owned(),
        copies => format!("{copies} storages have it"),
    }
}

pub(crate) fn rule(copies: u32) -> String {
    match copies {
        0 => NEVER.to_owned(),
        copies => format!("{ONCE} {}", once(copies)),
    }
}

pub(crate) fn votes(cast: usize, needed: u64) -> String {
    format!("{cast} of {needed} votes. {NOTHING_MOVES}")
}

pub(crate) fn not_filled(title: &str) -> String {
    format!("{title} is not filled in.")
}

pub(crate) fn name_taken(name: &str) -> String {
    format!("This network has a storage called {name} already.")
}

pub(crate) fn update_first(programs: &[String]) -> String {
    let short = |program: &String| {
        let name = program.rsplit('/').next();
        name.unwrap_or(program).to_owned()
    };
    let names: Vec<String> = programs.iter().map(short).collect();
    let (names, reads, them) = match names.as_slice() {
        [one] => (one.clone(), "reads", "it"),
        _ => (names.join(", "), "read", "them"),
    };
    format!(
        "{names} still {reads} files in a way that stops working once a storage keeps them. Update {them} in Apps, then add the storage."
    )
}

pub(crate) fn refuses(does: &str) -> String {
    format!("This node does not allow it to {does}.")
}

pub(crate) fn only_one(name: &str) -> String {
    format!("Only {name} has these files. If it is lost, they are lost.")
}

pub(crate) fn has(held: u64, lacked: u64) -> String {
    match lacked {
        0 => format!("Has {}", bytes(held)),
        lacked => format!("Has {}, lacks {}", bytes(held), bytes(lacked)),
    }
}

pub(crate) fn pieces(blobs: u64, held: u64) -> String {
    let pieces = design::plural(blobs, "piece", "pieces");
    format!("{} in {pieces}", bytes(held))
}

pub(crate) fn stopped_meanwhile(free: Option<u64>, stands_in: Option<&str>) -> String {
    let free = free.map_or_else(String::new, |free| {
        format!(", and this node has {} free", bytes(free))
    });
    let older = match stands_in {
        Some(name) => format!("Older files open from {name}."),
        None => "Older files do not open meanwhile.".to_owned(),
    };
    format!(
        "The network keeps running and new files still upload. They stay on validators until this works again{free}. {older}"
    )
}

pub(crate) fn taken_out(name: &str) -> String {
    format!("Take storage {name} off the list")
}

pub(crate) fn taken_out_safe(other: Option<&str>) -> String {
    let who = other.unwrap_or("This node");
    format!("{who} has every file, so nothing is lost and every file still opens.")
}

pub(crate) fn taken_out_lost(name: &str, alone: u64) -> String {
    format!(
        "Up to {} of what is in it is nowhere else. Those files stop opening until {name} is added again.",
        bytes(alone)
    )
}

pub(crate) fn keep_them_open(other: Option<&str>) -> String {
    let wait = other.map_or_else(String::new, |other| {
        format!("wait until {other} has every file, or ")
    });
    format!("To keep them open, {wait}bring every file back to the validators first.")
}

pub(crate) fn fewer(left: u32, now: u32) -> String {
    match left {
        0 => format!("{NEVER} from then on."),
        left => format!(
            "Validators will delete a file once {}, instead of {now}.",
            once(left)
        ),
    }
}

pub(crate) fn not_enough(free: u64) -> String {
    format!("This node has {} free, which is not enough.", bytes(free))
}

pub(crate) fn fetches(back: u64) -> String {
    format!(
        "Each validator fetches the files it let go of from the storage, {} for this node.",
        bytes(back)
    )
}

pub(crate) fn door(open: bool) -> Door {
    match open {
        true => Door {
            label: "Open the door",
            meaning: "anyone enrolls without an invite",
        },
        false => Door {
            label: "Close the door",
            meaning: "enrolling takes an invite",
        },
    }
}

pub(crate) struct Door {
    pub(crate) label: &'static str,
    pub(crate) meaning: &'static str,
}

pub(crate) fn pulse(answering: bool) -> &'static str {
    match answering {
        true => "Connected",
        false => "Not live",
    }
}

pub(crate) fn live_updates(silent: Option<&Error>) -> String {
    silent.map_or_else(
        || "Node status unavailable. Refresh to reconnect.".into(),
        |refusal| {
            format!(
                "Live updates unavailable: {}. Refresh to reconnect.",
                design::sentence(refusal)
            )
        },
    )
}

pub(crate) fn path(row: &PeerObservation) -> String {
    match (&row.paths, row.local) {
        (_, true) => THIS_NODE.to_owned(),
        (None, false) => "unknown".to_owned(),
        (Some(paths), false) if paths.is_empty() => "not connected".to_owned(),
        (Some(paths), false) => paths
            .iter()
            .map(|path| match path {
                PeerPath::Direct => "direct",
                PeerPath::Relayed => "relayed",
            })
            .collect::<Vec<_>>()
            .join(" and "),
    }
}

pub(crate) fn unheard(why: Unheard) -> &'static str {
    match why {
        Unheard::NotVoting => NOT_VOTING,
        Unheard::NoNetwork => NO_NETWORK,
    }
}

pub(crate) const NO_TRAFFIC: &str = "This node does not report its traffic.";
pub(crate) const NO_STORAGE: &str = "This node does not report its storage.";

pub(crate) fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    while value >= 1024. && unit + 1 < UNITS.len() {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub(crate) fn change(bytes_changed: i128) -> String {
    let size = bytes(u64::try_from(bytes_changed.unsigned_abs()).unwrap_or(u64::MAX));
    match bytes_changed.signum() {
        1 => format!("+{size}"),
        -1 => format!("−{size}"),
        _ => "no change".to_owned(),
    }
}

pub(crate) fn duration(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => design::plural(seconds, "second", "seconds"),
        60..3600 => design::plural(seconds / 60, "minute", "minutes"),
        3600..86_400 => design::plural(seconds / 3600, "hour", "hours"),
        _ => design::plural(seconds / 86_400, "day", "days"),
    }
}

pub(crate) struct EpochPlace {
    pub(crate) epoch: u64,
    pub(crate) into: u64,
    pub(crate) length: u64,
}

impl EpochPlace {
    pub(crate) fn of(status: &NodeStatus) -> Option<Self> {
        let length = status.epoch_length;
        (length > 0).then(|| Self {
            epoch: status.epoch,
            into: (status.height + 1) % length,
            length,
        })
    }

    pub(crate) fn next(&self) -> String {
        format!(
            "next in {}",
            design::plural(self.length - self.into, "block", "blocks")
        )
    }
}

pub(crate) fn carried(said: &Description) -> String {
    let fields = said.fields.iter().map(|field| {
        let value = view::described::text(&field.value);
        format!("{} {value}", field.label)
    });
    let parts: Vec<String> = std::iter::once(said.title.clone()).chain(fields).collect();
    parts.join(" · ")
}

pub(crate) fn waiting_caption(voting: &Voting, waiting: &Waiting, needed: u64) -> String {
    let voted = |voice: &&Vec<u8>| waiting.voters.contains(voice);
    let cast = voting.voices.iter().filter(voted).count();
    format!(
        "{} of {needed} · {}",
        waiting.voters.len(),
        yours(cast, voting.voices.len())
    )
}

fn yours(cast: usize, voices: usize) -> String {
    match (cast, voices) {
        (0, 1) => "yours has not voted".into(),
        (1, 1) => "yours voted".into(),
        (cast, voices) => format!("{cast} of your {voices} voted"),
    }
}

pub(crate) fn operator_unread(refusal: &Error) -> String {
    format!("operator unreadable: {}", design::sentence(refusal))
}

pub(crate) fn scheduled_caption(
    change: &Scheduled,
    schedule: &Schedule,
    names: &Names,
    status: Option<&NodeStatus>,
) -> String {
    let by = match change.by {
        Some(account) => names.member(&Principal::Account(account)),
        None => "vote".into(),
    };
    let Some(status) = status else {
        return format!("by {by}");
    };
    if change.height <= schedule.height {
        return format!("by {by} · due, waits to land");
    }
    let blocks = change.height.saturating_sub(status.height);
    match change.by {
        Some(_) => format!(
            "by {by} · validators can cancel for {} min",
            (blocks * status.block_time_ms).div_ceil(60_000)
        ),
        None => format!("by {by} · in {}", design::plural(blocks, "block", "blocks")),
    }
}
