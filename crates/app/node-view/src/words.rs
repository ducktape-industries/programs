//! Every word the view shows more than once or that tests read back: the reads' states, the list's
//! and panes' heads, the pulse, the epoch, the vote's labels, and why cells are empty.
//! What a vote does in words is `voting.rs`'s, a validator's status word `row.rs`'s.
use halo_contract::given::is_nothing;
use halo_contract::{Capability, Given, Share};
use node_wire::traffic::{Peer, PeerPath};
use validators_role::GOES_ON_WITH_ONE_AWAY;
use view::block_clock::BlockClock;
use view::design::bytes;
use view::prelude::*;

use crate::Unheard;
use crate::candidates::{Candidates, ENOUGH};
use crate::computers::Seat;
use crate::limits::{KINDS, Kind};
use crate::queries::Seating;
use crate::storage::Growth;

pub(crate) const NO_VALUE: &str = "—";
pub(crate) const IN_SYNC: Words = crate::sentences::in_sync_in_text;

pub(crate) const REMOVE_THEN: Words = crate::sentences::nothing_has_to_be_done_on_it;
pub(crate) const STAYS: Words = crate::sentences::only_validator_stays;
pub(crate) const NOBODY_ASKED_ONCE_SEATED: Words = crate::sentences::its_key_is_on_no;
pub(crate) const KEEPS_A_FULL_COPY: Words = crate::sentences::it_keeps_full_copy;

pub(crate) fn app_updated_first(program: &str) -> String {
    say!(
        network_has_yet_to_let_app,
        app = design::program_name(program)
    )
}

pub(crate) fn short_names(programs: &[String]) -> String {
    let short = programs.iter().map(|program| design::program_name(program));
    short.collect::<Vec<_>>().join(", ")
}

/// What a disk gained, and since when: a rate and what it leaves only once an hour was seen.
pub(crate) fn grown(growth: &Growth) -> (String, String) {
    let since = say!(
        since_since_ms_elapsed_ms,
        since_ms = design::clock(growth.since_ms),
        elapsed_ms = duration(growth.elapsed_ms)
    );
    let Some(hourly) = growth.hourly else {
        let grew = growth.used.map_or(NO_VALUE.to_owned(), change);
        return (grew, since);
    };
    let lasts = growth.available_lasts_ms.map_or_else(
        || say!(no_forecast).to_owned(),
        |lasts| say!(full_in_lasts_at_that, lasts = duration(lasts)),
    );
    let rate = say!(hourly_h, hourly = change(hourly));
    (rate, format!("{since} · {lasts}"))
}

pub(crate) fn pulse(answering: bool) -> &'static str {
    match answering {
        true => say!(connected),
        false => say!(not_live),
    }
}

pub(crate) fn live_updates(silent: &Error) -> String {
    say!(
        live_updates_unavailable_silent,
        silent = design::sentence(silent)
    )
}

pub(crate) fn path(row: &Peer) -> String {
    match (&row.paths, row.local) {
        (_, true) => say!(this_node_in_text).to_owned(),
        (None, false) => say!(unknown).to_owned(),
        (Some(paths), false) if paths.is_empty() => say!(not_connected).to_owned(),
        (Some(paths), false) => match (
            paths.contains(&PeerPath::Direct),
            paths.contains(&PeerPath::Relayed),
        ) {
            (true, true) => say!(direct_and_relayed).to_owned(),
            (_, false) => say!(direct).to_owned(),
            (false, true) => say!(relayed).to_owned(),
        },
    }
}

/// The path said where the network is what a reader looks at, beside whether it is connected.
pub(crate) fn path_from_here(row: &Peer) -> String {
    let is_apart = !row.local && row.paths.as_ref().is_some_and(Vec::is_empty);
    match is_apart {
        true => say!(not_connected_to_this_node).to_owned(),
        false => path(row),
    }
}

pub(crate) fn unheard(why: Unheard) -> &'static str {
    match why {
        Unheard::NotVoting => say!(node_this_app_is_connected),
        Unheard::NoNetwork => say!(this_node_doesnt_report_its),
    }
}

pub(crate) fn change(bytes_changed: i128) -> String {
    let size = bytes(u64::try_from(bytes_changed.unsigned_abs()).unwrap_or(u64::MAX));
    match bytes_changed.signum() {
        1 => format!("+{size}"),
        -1 => format!("−{size}"),
        _ => say!(no_change).to_owned(),
    }
}

pub(crate) fn duration(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => say!(seconds, seconds),
        60..3600 => say!(minutes, seconds = seconds / 60),
        3600..86_400 => say!(hours, seconds = seconds / 3600),
        _ => say!(days, seconds = seconds / 86_400),
    }
}

pub(crate) struct EpochPlace {
    pub(crate) epoch: u64,
    pub(crate) into: u64,
    pub(crate) length: u64,
    pub(crate) block_ms: u64,
}

impl EpochPlace {
    pub(crate) fn of(status: &NodeStatus) -> Option<Self> {
        let length = status.epoch_length;
        (length > 0).then(|| Self {
            epoch: status.epoch,
            into: (status.height + 1) % length,
            length,
            block_ms: status.block_time_ms,
        })
    }

    pub(crate) fn next(&self) -> String {
        let pace = BlockClock {
            block_ms: self.block_ms,
            ..BlockClock::default()
        };
        say!(next_in, length = pace.takes(self.length - self.into))
    }
}

pub(crate) fn refused(why: &str) -> String {
    format!("{}.", design::capital(design::clause(why)))
}

pub(crate) fn why_enough(stands: &Candidates) -> String {
    let validators = stands.validators;
    let has = match validators {
        1 => say!(network_has_one_validator).to_owned(),
        few if few < GOES_ON_WITH_ONE_AWAY as u64 => say!(network_has_few_validators, validators),
        _ => say!(network_has_validators, validators),
    };
    format!(
        "{has} {}",
        say!(with_enough_network_goes_on, enough = ENOUGH)
    )
}

pub(crate) fn needs_no_vote(stands: &Candidates) -> String {
    let why = match stands.validators {
        1 => {
            let one = say!(one_validator_is_enough, enough = ENOUGH);
            format!(
                "{one} {}",
                say!(with_enough_network_goes_on, enough = ENOUGH)
            )
        }
        _ => why_enough(stands),
    };
    let computers = stands.could_validate();
    format!("{why} {}", say!(computers_have_caught_up, computers))
}

/// What a computer's own node said of itself, for whoever is about to vote it in.
pub(crate) fn follows(seating: &Seating) -> Option<String> {
    let at = seating.caught_up?;
    Some(match seating.awaited {
        Some(since) if at >= since => say!(it_answered_at_block, at),
        Some(_) => say!(it_hasnt_answered_this_vote).to_owned(),
        None => say!(it_said_at_block, at),
    })
}

pub(crate) fn operated_by(operator: &str, computer: Option<String>) -> String {
    match computer {
        Some(computer) => say!(operated_by_operator_computer, operator, computer),
        None => say!(operated_by_operator, operator),
    }
}

pub(crate) fn suspended(computer: &str) -> String {
    say!(computer_suspended, computer)
}

pub(crate) fn operator_unread(refusal: &Error) -> String {
    say!(
        operator_unreadable_refusal,
        refusal = design::sentence(refusal)
    )
}

pub(crate) fn another_computers(key: &str) -> String {
    say!(another_computer_signed_this_key, key)
}

pub(crate) fn for_another_account(account: u64) -> String {
    say!(this_is_for_account_account, account)
}

pub(crate) fn full_node_keeps(network: &str) -> String {
    say!(it_keeps_copy_of_everything, network)
}

pub(crate) fn line_is_made_in_the_app(network: &str) -> String {
    say!(line_is_made_in_the_app, network)
}

pub(crate) fn full_node_needs_a_server(network: &str) -> String {
    say!(it_can_be_full_node, network)
}

pub(crate) fn full_node(network: &str) -> String {
    say!(full_node_keeps_copy_of_everything, network)
}

/// Whose the computer that runs a line becomes, and how.
pub(crate) fn whose_it_becomes(asks: bool) -> &'static str {
    match asks {
        false => say!(first_computer_that_runs_it),
        true => say!(computer_that_runs_it_asks),
    }
}

pub(crate) fn runs(count: usize) -> String {
    say!(count_on, count)
}

pub(crate) fn what_runs(titles: Vec<String>, others: usize) -> String {
    let others = match (others, titles.is_empty()) {
        (0, _) => None,
        (others, true) => Some(say!(apps, others)),
        (others, false) => Some(say!(more_apps, others)),
    };
    let each: Vec<String> = titles.into_iter().chain(others).collect();
    each.join(", ")
}

pub(crate) fn anyone_can_use_it(network: &str) -> String {
    say!(anyone_in_network_can_use, network)
}

/// Whom the programs on a computer answer, by the switch that opens it to everyone.
pub(crate) fn whom_all_answer(is_open: bool) -> &'static str {
    match is_open {
        true => say!(every_program_that_is_on_here),
        false => say!(while_it_is_off_each_program),
    }
}

pub(crate) fn unnamed_work_comes(network: &str) -> String {
    say!(work_that_names_no_computer_comes, network)
}

pub(crate) fn unnamed_work_comes_for(network: &str, titles: &[String]) -> String {
    let titles = design::listed(titles);
    say!(work_that_names_no_computer_comes_for, titles, network)
}

/// What a program has its owner's yes to there: what it can do, and what it could once the network let it ask.
pub(crate) fn can(may: &Given, waits: &Given) -> Option<String> {
    let now = (!is_nothing(may)).then(|| say!(it_can, powers = design::powers(may)));
    let later = (!is_nothing(waits))
        .then(|| say!(once_network_allows_it_too, powers = design::powers(waits)));
    let said: Vec<String> = now.into_iter().chain(later).collect();
    (!said.is_empty()).then(|| said.join(" "))
}

pub(crate) fn can_for_each(may: &Given) -> Option<String> {
    (!is_nothing(may)).then(|| say!(for_each_of_them_it_can, powers = design::powers(may)))
}

pub(crate) fn asks_for_more(asks: &Given, is_kept_back: bool) -> String {
    let asks = design::powers(asks);
    match is_kept_back {
        true => say!(it_needs_to_and_does_not_run, asks),
        false => say!(it_also_asks_to_and_runs, asks),
    }
}

pub(crate) fn cannot_write(name: &str, network: &str, why: &str) -> String {
    let why = why.trim_end_matches('.');
    say!(name_cannot_write_to_network, name, network, why)
}

pub(crate) fn added(day: Option<&str>) -> Option<String> {
    day.map(|day| say!(added_day, day))
}

pub(crate) fn joined(day: Option<&str>) -> Option<String> {
    day.map(|day| say!(joined_day, day))
}

pub(crate) fn it_came(name: &str, on: usize, works: usize) -> String {
    match (on, works) {
        (0, _) => say!(name_is_yours_switch_on, name),
        (_, 0) => say!(name_is_yours_what_it, name),
        _ => say!(name_is_yours_and_what, name),
    }
}

pub(crate) fn for_anyone(network: &str) -> String {
    say!(for_everyone_in_network, network)
}

pub(crate) fn anyone_in(network: &str) -> String {
    say!(anyone_in_network, network)
}

pub(crate) fn answers_everyone(network: &str) -> String {
    say!(answers_everyone_in_network, network)
}

/// Whom a program on the reader's own computer answers.
pub(crate) fn answers(the_reader: bool, others: Vec<String>) -> String {
    match (the_reader, others.is_empty()) {
        (true, true) => say!(answers_only_you_so_far).to_owned(),
        (false, true) => say!(answers_nobody_yet).to_owned(),
        (_, false) => {
            let you = the_reader.then(|| say!(you).to_owned());
            let names: Vec<String> = you.into_iter().chain(others).collect();
            say!(answers_names, names = design::listed(&names))
        }
    }
}

/// Whom a program answers on a computer that is somebody else's.
pub(crate) fn for_whom(others: Vec<String>, for_its_owner: bool) -> String {
    let owner = for_its_owner.then(|| say!(its_owner).to_owned());
    let names: Vec<String> = owner.into_iter().chain(others).collect();
    match names.is_empty() {
        true => say!(for_nobody_yet).to_owned(),
        false => say!(for_names, names = design::listed(&names)),
    }
}

pub(crate) fn cannot(name: &str, whys: &[String], unsaid: &[Capability], is_here: bool) -> String {
    if whys.is_empty() {
        let each: Vec<String> = unsaid
            .iter()
            .map(|power| power.as_str().to_owned())
            .collect();
        return say!(name_cannot_do_this_yet, name, lacks = each.join(", "));
    }
    let whys = whys.join(". ");
    match is_here {
        true => say!(name_cannot_yet_switch_again, name, whys),
        false => say!(name_cannot_yet_run_line_again, name, whys),
    }
}

pub(crate) fn can_in_part(name: &str, whys: &[String]) -> String {
    say!(name_does_this_but_not_all, name, whys = whys.join(". "))
}

pub(crate) fn fails(why: &str) -> String {
    let why = why.trim_end_matches('.');
    say!(it_is_on_but_does, why)
}

pub(crate) fn more_apps(others: usize) -> String {
    say!(more_apps_use_computers, others)
}

pub(crate) fn on_computers(count: usize) -> String {
    say!(on_computers, count)
}

pub(crate) fn who_may(title: &str, name: &str) -> String {
    say!(who_may_use_title_on_name, title, name)
}

pub(crate) fn remove_from(network: &str) -> String {
    say!(remove_from_network, network)
}

pub(crate) fn remove_asked(name: &str, network: &str) -> String {
    say!(remove_name_from_network, name, network)
}

pub(crate) fn once_removed(seat: Seat, network: &str) -> Vec<String> {
    let copy = say!(its_copy_of_network_stays, network);
    match seat {
        Seat::Lends => vec![REMOVE_THEN.to_owned()],
        Seat::Follows => vec![copy],
        Seat::Votes { others } => {
            vec![say!(it_votes_for_network, network, others), copy]
        }
    }
}

pub(crate) fn asks_you(network: &str) -> String {
    say!(this_computer_joined_network_and, network)
}

pub(crate) fn asks_from_here(network: &str) -> String {
    say!(this_is_computer_you_are, network)
}

pub(crate) fn key(short: &str) -> String {
    say!(key_short, short)
}

pub(crate) fn fingerprint(fingerprint: &str) -> String {
    say!(fingerprint_fingerprint, fingerprint)
}

impl Kind {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Kind::Cpus => say!(cpus),
            Kind::Memory => say!(memory),
            Kind::Disk => say!(disk),
        }
    }

    /// What its field asks for.
    pub(crate) fn asked(self) -> &'static str {
        match self {
            Kind::Cpus => say!(cpus),
            Kind::Memory => say!(memory_in_gb),
            Kind::Disk => say!(disk_in_gb),
        }
    }
}

pub(crate) fn how_much_may_use(network: &str) -> String {
    say!(how_much_network_may_use, network)
}

pub(crate) fn how_much_of_it(name: &str, network: &str) -> String {
    say!(how_much_of_name_may_network_use, name, network)
}

/// Nothing is limited, and `most` is what there is.
pub(crate) fn no_limit(network: &str, name: &str, most: &Share) -> String {
    let each = KINDS.into_iter().filter_map(|kind| {
        let there = all_there_is(kind, kind.of(most)?);
        Some(match kind {
            Kind::Cpus => say!(count_cpus, count = there),
            Kind::Memory => say!(gb_of_memory, gb = there),
            Kind::Disk => say!(gb_of_disk, gb = there),
        })
    });
    let most = design::listed(&each.collect::<Vec<_>>());
    say!(no_limit_but_what_name_is_set_up_for, network, name, most)
}

pub(crate) fn shares_this(name: &str, network: &str) -> String {
    say!(what_runs_on_name_shares_this, name, network)
}

pub(crate) fn keeps_no_limit(name: &str) -> String {
    say!(name_cannot_keep_limit_yet, name)
}

pub(crate) fn who_reads_the_logs(network: &str, asks_each_time: bool) -> String {
    match asks_each_time {
        true => say!(agent_asks_for_each_log, network),
        false => say!(agent_let_in_reads_every_log, network),
    }
}

pub(crate) fn keeps_no_logs(name: &str) -> String {
    say!(name_keeps_no_logs_yet, name)
}

pub(crate) fn keeps_no_log_of(titles: &[String]) -> String {
    say!(no_log_is_kept_of, titles = design::listed(titles))
}

pub(crate) fn cannot_be_limited(name: &str, kinds: &str) -> String {
    say!(kinds_cannot_be_limited_on_name, name, kinds)
}

pub(crate) fn limit(kind: Kind, limit: Option<u64>) -> String {
    match limit {
        None => say!(no_limit).to_owned(),
        Some(limit) if kind == Kind::Cpus => kind.written(limit),
        Some(limit) => say!(count_gb, count = kind.written(limit)),
    }
}

/// All there is of `kind`, in whole gigabytes.
fn all_there_is(kind: Kind, most: u64) -> String {
    match kind {
        Kind::Cpus => kind.written(most),
        Kind::Memory | Kind::Disk => say!(count_gb, count = design::grouped(most >> 30)),
    }
}

pub(crate) fn of_most(kind: Kind, most: u64) -> String {
    say!(of_most, most = all_there_is(kind, most))
}

pub(crate) fn asks_for_lines(agent: &str, count: u32) -> String {
    say!(asks_for_lines, agent, count)
}

pub(crate) fn if_allowed(agent: &str, count: u32, network: &str) -> String {
    say!(if_allowed_to_read, agent, count, network)
}
