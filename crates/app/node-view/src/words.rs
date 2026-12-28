//! Every word the view shows more than once or that tests read back: the reads' states, the list's
//! and panes' heads, the pulse, the epoch, the vote's labels, and why cells are empty.
//! What a vote does in words is `voting.rs`'s, a validator's status word `row.rs`'s.
use hosting_view::{Computer, Does};
use node_wire::traffic::{Peer, PeerPath};
use program::requires::StatedOnAComputer;
use view::prelude::*;

use crate::Unheard;
use crate::computers::Seat;
use crate::storage::Growth;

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
pub(crate) const NODE_KEY: &str = "node key";
pub(crate) const ADDRESS: &str = "Address";
pub(crate) const THIS_NODE: &str = "this node";
pub(crate) const ON_NO_ACCOUNT: &str = "on no account";
pub(crate) const HERE: &str = "This node";
pub(crate) const DOESNT_PROPOSE: &str = "Doesn't propose";
pub(crate) const SIGNED: &str = "Signed";
pub(crate) const PATH: &str = "Path";
pub(crate) const OUT: &str = "Out";
pub(crate) const IN: &str = "In";
pub(crate) const DISK: &str = "Disk";
pub(crate) const STORAGE: &str = "Storage";
pub(crate) const BLOB_STORE: &str = "Blob store";
pub(crate) const BARS: &str = "Bars, from the left. Disk: the node's workspace, the rest in use, free. Blob store: live, dead.";
pub(crate) const PROGRAM_STATE: &str = "Program state";
pub(crate) const GROWTH: &str = "Growth";
pub(crate) const ELSEWHERE: &str = "A node reports its disk and history only to a client connected to it: this pane shows what the connected node hears of this one.";
pub(crate) const NOTHING_RETAINED: &str =
    "No retained facts in this window. Nothing is measured as zero.";
pub(crate) const CHART_NOTE: &str =
    "Shaded columns: no measurement. Pointing at a block picks it on every chart.";
pub(crate) const PICK_A_BLOCK: &str = "Pick a block to see how this node processed it.";
pub(crate) const NOT_MEASURED: &str = "This node remembers no processing of the block picked.";
pub(crate) const NO_NETWORK: &str =
    "This node doesn't report its validators' votes. Update the node.";
pub(crate) const NOT_VOTING: &str = "The node this app is connected to isn't voting right now, so it can't see the validators' votes.";
pub(crate) const ONLY_VALIDATOR: &str = "This is the only validator, so it can't be demoted or removed: the network would stop. Promote another computer first.";

pub(crate) const WHOLE_NETWORK: &str = "What the whole network agrees on, like who may join and how often it makes a block, is in Network settings.";
pub(crate) const NOBODY_ASKED: &str = "Nobody is asked for its votes";
pub(crate) const NOBODY_ASKED_WHY: &str = "This computer votes for the network, but its key is on no account, so a vote that needs it reaches nobody. Whoever has an account here and can run a command on it can take its votes on.";
pub(crate) const NOBODY_ASKED_ONCE_SEATED: &str = "Its key is on no account. Once it is a validator, nobody is asked for its votes until someone takes them on, on this page.";
pub(crate) const TAKE_ON: &str = "Take on its votes";
pub(crate) const RUN_THERE: &str = "Run this on that computer, with the same --workspace its node runs with, if it has one. Then paste what it prints.";
pub(crate) const THIS_COMMAND: &str = "this command";
pub(crate) const PRINTED: &str = "What it printed";
pub(crate) const NOT_WHAT_IT_PRINTS: &str =
    "This is not what the command prints. Copy all of it, from { to }.";
pub(crate) const MADE_UNREAD: &str =
    "An account was made for it, but its number can’t be read. Press again to go on with it.";
pub(crate) const TAKEN: &str =
    "You vote for this computer now. Approvals asks you for each vote that is open.";
pub(crate) const TAKEN_FROM_THE_NEXT: &str =
    "You vote for this computer now. Approvals asks you from the next vote on.";
pub(crate) const ENACTS_NOW: &str =
    "Your vote reaches the quorum: this happens now, and a vote can't be taken back.";
pub(crate) const VOTE_AND_ENACT: &str = "Vote and enact";
pub(crate) const NOT_NOW: &str = "Not now";
pub(crate) const VOTING: &str = "Sending your vote";
pub(crate) const DISMISS: &str = "Dismiss";

pub(crate) const YOUR_COMPUTERS: &str = "Your computers";
pub(crate) const YOUR_COMPUTER: &str = "Your computer";
pub(crate) const READING_COMPUTERS: &str = "Reading your computers";
pub(crate) const ADD_COMPUTER: &str = "Add a computer";
pub(crate) const ADD_FULL_NODE: &str = "Add a full node";
pub(crate) const PASTE_THERE: &str = "Open a terminal on the computer you want to add, a Linux computer or a Mac, and paste this line.";
pub(crate) const MAKING_LINE: &str = "Making the line";
pub(crate) const COPY_LINE: &str = "Copy the line";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const WAITING_FOR_IT: &str = "Waiting for the computer. It shows up here by itself.";
pub(crate) const FULL_COMES: &str =
    "Waiting for the computer. It shows up here once it has copied the network, in a few minutes.";
pub(crate) const WORKS_ONCE: &str = "The line works once. The first computer that runs it becomes yours, so give it to nobody else.";
pub(crate) const WORKS_ONCE_AND_ASKS: &str = "The line works once. The computer that runs it then asks here to be yours. Say yes only if the key it shows here is the one on its own terminal.";
pub(crate) const NO_LINE: &str = "The network answered with no line.";
pub(crate) const NOTHING_RUNS_YET: &str =
    "Nothing runs on that computer until you switch it on here.";
pub(crate) const THEN_YOU_SWITCH_ON: &str = "Once it is yours, you switch on what it may do.";
pub(crate) const ALL_MY_AGENTS: &str = "All my agents, new ones too";
pub(crate) const LENT: &str = "Also on all your computers";
pub(crate) const LEND: &str = "Let in someone else's agents";
pub(crate) const LENDS: &str = "Whoever is let in here may use every computer of yours, new ones too, and so may the agents they manage. They can also restart the node on any of them. If that computer alone runs the network, the network stops for those few seconds.";
pub(crate) const FIND_WHOM: &str = "Search by name";
pub(crate) const THIS_ONE: &str = "For the computer you are using now, turn on its switch in Settings, Networks. It needs no line.";
pub(crate) const FULL_NODE_INSTEAD: &str = "Make it a full node instead";
pub(crate) const FULL_NODE_MADE_AT: &str =
    "Its line is made in the app on a computer that already runs one of the network's validators.";
pub(crate) const FULL_NODE_ONCE: &str = "The line works once, in the next 7 days. The first computer that runs it becomes yours, so give it to nobody else.";
pub(crate) const NOTHING_ON: &str = "Nothing on yet";
pub(crate) const ASKS_TO_BE_YOURS: &str = "Asks to be yours";
pub(crate) const THIS_COMPUTER: &str = "this computer";
pub(crate) const WHAT_IT_MAY_DO: &str = "What it may do";
pub(crate) const WHAT_YOU_ALLOW: &str = "What you allow";
pub(crate) const LET_RUN_ANY_COMMAND: &str = "Let apps run any command";
const AS_WHOM: &str = "As the person who started Ducktape there.";
pub(crate) const CHANGE: &str = "Change";
pub(crate) const FOR_NO_AGENT: &str = "For no agent yet";
pub(crate) const MAKE_IT_MINE: &str = "Make it mine";
pub(crate) const TURN_IT_AWAY: &str = "Turn it away";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const REMOVE_WHAT: &str = "What runs on it now stops, and agents no longer see it. The files made there stay on that computer.";
pub(crate) const REMOVE_THEN: &str =
    "Ducktape on it then stops by itself. To add it again, use a new line.";
pub(crate) const STAYS: &str = "This is the only validator, so it can't be removed: the network would stop. Promote another computer first.";
pub(crate) const NOT_YOURS: &str = "This computer is not one of yours here.";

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
pub(crate) const OTHERS_OPEN_IN_SOFTWARE: &str = "Nothing to switch on here. Each opens in Software, which shows the computers it runs on and can run it on yours.";
pub(crate) const FREES_NOTHING: &str =
    "This one takes the disk of a validator, so that validator frees none of it.";
pub(crate) const NO_KIND: &str =
    "No app here runs a storage yet. Add one in Software, then come back.";
pub(crate) const READING_KINDS: &str = "Reading the kinds of storage";
pub(crate) const FILL_IT_IN: &str = "The form is ready to fill in.";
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

pub(crate) fn saved(name: &str) -> String {
    format!("Settings of {name} saved")
}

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

pub(crate) fn short_names(programs: &[String]) -> String {
    let short = programs.iter().map(|program| design::program_name(program));
    short.collect::<Vec<_>>().join(", ")
}

/// What a disk gained, and since when: a rate and what it leaves only once an hour was seen.
pub(crate) fn grown(growth: &Growth) -> (String, String) {
    let since = format!(
        "since {} ({})",
        design::clock(growth.since_ms),
        duration(growth.elapsed_ms)
    );
    let Some(hourly) = growth.hourly else {
        let grew = growth.used.map_or(NO_VALUE.to_owned(), change);
        return (grew, since);
    };
    let lasts = growth.available_lasts_ms.map_or_else(
        || "no forecast".to_owned(),
        |lasts| format!("full in {} at that rate", duration(lasts)),
    );
    let rate = format!("{} / h", change(hourly));
    (rate, format!("{since} · {lasts}"))
}

pub(crate) fn update_first(programs: &[String]) -> String {
    let names = short_names(programs);
    let (reads, them) = match programs.len() {
        1 => ("reads", "it"),
        _ => ("read", "them"),
    };
    format!(
        "{names} still {reads} files in a way that stops working once a storage keeps them. Update {them} in Software, then add the storage."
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

pub(crate) fn pulse(answering: bool) -> &'static str {
    match answering {
        true => "Connected",
        false => "Not live",
    }
}

pub(crate) fn live_updates(silent: &Error) -> String {
    format!("Live updates unavailable: {}", design::sentence(silent))
}

pub(crate) fn path(row: &Peer) -> String {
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

/// The path said where the network is what a reader looks at, beside whether it is connected.
pub(crate) fn path_from_here(row: &Peer) -> String {
    let is_apart = !row.local && row.paths.as_ref().is_some_and(Vec::is_empty);
    match is_apart {
        true => "not connected to this node".to_owned(),
        false => path(row),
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

pub(crate) fn operated_by(operator: &str, computer: Option<String>) -> String {
    match computer {
        Some(computer) => format!("operated by {operator} ({computer})"),
        None => format!("operated by {operator}"),
    }
}

pub(crate) fn suspended(computer: &str) -> String {
    format!("{computer}, suspended")
}

pub(crate) fn operator_unread(refusal: &Error) -> String {
    format!("operator unreadable: {}", design::sentence(refusal))
}

pub(crate) fn another_computers(key: &str) -> String {
    format!("Another computer signed this, {key}. Run the command on the one this page is about.")
}

pub(crate) fn for_another_account(account: u64) -> String {
    format!("This is for account {account}. Run the command as it stands here.")
}

pub(crate) fn full_node_keeps(network: &str) -> String {
    format!(
        "It keeps a copy of everything in {network}, and can help run the network. {FULL_NODE_MADE_AT}"
    )
}

pub(crate) fn makes_none(refused: &Error) -> String {
    format!("{FULL_NODE_MADE_AT} {}", design::sentence(refused))
}

pub(crate) fn full_node_line(network: &str) -> String {
    format!(
        "A full node keeps a copy of everything in {network}, and can help run the network. Paste this line on a computer that stays on."
    )
}

pub(crate) fn runs(count: usize) -> String {
    format!("{} on", design::grouped(count as u64))
}

pub(crate) fn what_runs(titles: Vec<String>, others: usize) -> String {
    let others = match (others, titles.is_empty()) {
        (0, _) => None,
        (others, true) => Some(design::plural(others as u64, "app", "apps")),
        (others, false) => Some(design::plural(others as u64, "more app", "more apps")),
    };
    let each: Vec<String> = titles.into_iter().chain(others).collect();
    each.join(", ")
}

pub(crate) fn let_run_apps(network: &str, name: &str) -> String {
    format!("Let {network} run apps on {name}")
}

pub(crate) fn network_places(allowed: bool) -> &'static str {
    match allowed {
        true => {
            "The validators, and whoever they put in charge of an app, can run it there too. Turned off, only you can, and what is on answers you alone, or all your agents where you chose all of them."
        }
        false => {
            "Only you run apps there. Turned on, the validators, and whoever they put in charge of an app, can run it there too."
        }
    }
}

pub(crate) fn any_command(computer: &Computer) -> String {
    fn titles<'a>(does: impl Iterator<Item = &'a Does>) -> Vec<String> {
        let by_command = does.filter(|does| does.by_command);
        by_command.map(|does| does.title.clone()).collect()
    }
    let allowed = computer.rules.any_command;
    let what = match allowed {
        true => [titles(computer.on()), computer.others_by_command.clone()].concat(),
        false => titles(computer.does.iter()),
    };
    let is_one = what.len() == 1;
    let listed = design::listed(&what);
    let then = match (allowed, is_one) {
        (true, true) => format!("Turned off, {listed} goes off too."),
        (true, false) => format!("Turned off, {listed} go off too."),
        (false, true) => format!("{listed} needs it, and turns it on by itself."),
        (false, false) => format!("{listed} need it, and turn it on by themselves."),
    };
    match what.is_empty() {
        true => AS_WHOM.to_owned(),
        false => format!("{AS_WHOM} {then}"),
    }
}

pub(crate) fn cannot_write(name: &str, network: &str, why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("{name} cannot write to {network} yet: {why}.")
}

pub(crate) fn added(day: Option<&str>) -> Option<String> {
    day.map(|day| format!("Added {day}"))
}

pub(crate) fn joined(day: Option<&str>) -> Option<String> {
    day.map(|day| format!("joined {day}"))
}

pub(crate) fn it_came(name: &str, on: usize, works: usize) -> String {
    match (on, works) {
        (0, _) => format!("{name} is yours. Switch on what it may do."),
        (_, 0) => format!("{name} is yours. What it still lacks stands below."),
        _ => format!("{name} is yours, and what is on below works already."),
    }
}

pub(crate) fn starts(each: &[StatedOnAComputer], lent: &[String]) -> Option<String> {
    let whom = match lent.is_empty() {
        true => "all your agents".to_owned(),
        false => format!("all your agents and for {}", design::listed(lent)),
    };
    let each = each.iter().map(|starts| {
        let title = starts.title.trim_end_matches('.');
        format!("{title} is then on for {whom}: {}", starts.says)
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| each.join(" "))
}

pub(crate) fn for_anyone(network: &str) -> String {
    format!("For everyone in {network}")
}

pub(crate) fn for_all_mine(others: &[String], has_agents: bool) -> String {
    match (others.is_empty(), has_agents) {
        (true, true) => "For all your agents, new ones too".to_owned(),
        (false, true) => {
            let others = design::listed(others);
            format!("For all your agents, new ones too, and for {others}")
        }
        (false, false) => format!(
            "For {}, and for all your agents once you have one",
            design::listed(others)
        ),
        (true, false) => {
            "For all your agents. You have none here yet: press Change to let in someone else's."
                .to_owned()
        }
    }
}

pub(crate) fn for_named(names: &[String], has_agents: bool, network: &str) -> String {
    match (names.is_empty(), has_agents) {
        (false, _) => format!("For {}", design::listed(names)),
        (true, true) => FOR_NO_AGENT.to_owned(),
        (true, false) => format!("{FOR_NO_AGENT}. Once you have one in {network}, choose it here."),
    }
}

pub(crate) fn only_on(name: &str) -> String {
    format!("Only on {name}")
}

pub(crate) fn cannot(name: &str, whys: &[String], is_here: bool) -> String {
    if whys.is_empty() {
        return format!("{name} cannot do this yet, and has not said why.");
    }
    let whys = whys.join(". ");
    let whys = whys.trim_end_matches('.');
    let again = match is_here {
        true => "switch this computer off and on again in Settings, Networks",
        false => "run the line there again",
    };
    format!("{name} cannot do this yet: {whys}. Once that is put right, {again}.")
}

pub(crate) fn fails(why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("It is on, but does not run: {why}.")
}

pub(crate) fn waits_for_votes(votes: u64, needed: u64, network: &str) -> String {
    format!(
        "Waiting for the validators: {votes} of {needed} agreed. Everyone in {network} would use it here, so they decide it together."
    )
}

pub(crate) fn for_everyone_on(title: &str, computer: &str) -> String {
    format!("{title} for everyone, on the computer {computer}")
}

pub(crate) fn more_apps(others: usize) -> String {
    match others {
        1 => "1 more app uses computers".to_owned(),
        others => format!("{} more apps use computers", design::grouped(others as u64)),
    }
}

pub(crate) fn on_computers(count: usize) -> String {
    match count {
        0 => "No computer".to_owned(),
        count => design::plural(count as u64, "computer", "computers"),
    }
}

pub(crate) fn who_may(title: &str, name: &str) -> String {
    let mut letters = title.chars();
    let first = letters.next().map(char::to_lowercase);
    let title: String = first.into_iter().flatten().chain(letters).collect();
    format!("Who may use {title} on {name}")
}

pub(crate) fn left_out(name: &str) -> String {
    format!("An agent you leave out asks you when it needs {name}.")
}

pub(crate) fn remove_from(network: &str) -> String {
    format!("Remove from {network}")
}

pub(crate) fn remove_asked(name: &str, network: &str) -> String {
    format!("Remove {name} from {network}?")
}

pub(crate) fn once_removed(seat: Seat, network: &str) -> Vec<String> {
    let copy = format!(
        "Its copy of {network} stays on it until it is removed there. To add it again, use a new line."
    );
    match seat {
        Seat::Lends => vec![REMOVE_THEN.to_owned()],
        Seat::Follows => vec![copy],
        Seat::Votes { others } => {
            let left = design::plural(others as u64, "validator is", "validators are");
            let ends = format!("It votes for {network}, and that ends too: {left} left.");
            vec![ends, copy]
        }
    }
}

pub(crate) fn asks_you(network: &str) -> String {
    format!(
        "This computer joined {network} and named you as its owner. Any computer can call itself what it likes, so compare the key: make it yours only if the terminal of your computer shows this one. Nothing runs on it until then."
    )
}

pub(crate) fn asks_from_here(network: &str) -> String {
    format!(
        "This is the computer you are using now. It joined {network} and named you as its owner. Nothing runs on it until you make it yours."
    )
}

pub(crate) fn key(short: &str) -> String {
    format!("Key {short}")
}
