//! Every word the view shows more than once or that tests read back: the reads' states, the list's
//! and panes' heads, the pulse, the epoch, the vote's labels, and why cells are empty.
//! What a vote does in words is `voting.rs`'s, a validator's status word `row.rs`'s.
use halo_contract::{Capability, Share};
use hosting_view::May;
use node_wire::traffic::{Peer, PeerPath};
use valset_contract::{Candidates, GOES_ON_WITH_ONE_AWAY, Seating};
use view::prelude::*;

use crate::Unheard;
use crate::computers::Seat;
use crate::limits::{KINDS, Kind};
use crate::storage::Growth;

pub(crate) const NO_VALUE: &str = "—";
pub(crate) const IN_SYNC: Words = crate::sentences::in_sync_in_text;

pub(crate) const COUNTING: Words = crate::sentences::older_files_are_still_being;
pub(crate) const REMOVE_THEN: Words = crate::sentences::nothing_has_to_be_done_on_it;
pub(crate) const STAYS: Words = crate::sentences::only_validator_stays;
pub(crate) const NOBODY_ASKED_ONCE_SEATED: Words = crate::sentences::its_key_is_on_no;
pub(crate) const KEEPS_A_FULL_COPY: Words = crate::sentences::it_keeps_full_copy;

pub(crate) fn saved(name: &str) -> String {
    say!(settings_of_name_saved, name)
}

pub(crate) fn only_listed(why: &str) -> String {
    say!(storage_was_voted_for_when, why)
}

pub(crate) fn once(copies: u32) -> String {
    match copies {
        0 => say!(never_validators_keep_every_file).to_owned(),
        1 => say!(n1_storage_has_it).to_owned(),
        copies => say!(copies_storages_have_it, copies),
    }
}

pub(crate) fn rule(copies: u32) -> String {
    match copies {
        0 => say!(validators_keep_every_file).to_owned(),
        copies => say!(validators_delete_file_once, copies),
    }
}

pub(crate) fn votes(cast: usize, needed: u64) -> String {
    say!(cast_of_needed_votes_no, cast, needed)
}

pub(crate) fn not_filled(title: &str) -> String {
    say!(title_is_not_filled_in, title)
}

pub(crate) fn name_taken(name: &str) -> String {
    say!(this_network_has_storage_called, name)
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

pub(crate) fn update_first(programs: &[String]) -> String {
    let names = short_names(programs);
    say!(names_still_reads_files_in, names, count = programs.len())
}

pub(crate) fn only_one(name: &str) -> String {
    say!(only_name_has_these_files, name)
}

pub(crate) fn has(held: u64, lacked: u64) -> String {
    match lacked {
        0 => say!(has_held, held = bytes(held)),
        lacked => say!(
            has_held_lacks_lacked,
            held = bytes(held),
            lacked = bytes(lacked)
        ),
    }
}

pub(crate) fn pieces(blobs: u64, held: u64) -> String {
    let pieces = say!(pieces, blobs);
    say!(held_in_pieces, held = bytes(held), pieces)
}

pub(crate) fn stopped_meanwhile(free: Option<u64>, stands_in: Option<&str>) -> String {
    let older = match stands_in {
        Some(name) => say!(older_files_open_from_name, name),
        None => say!(older_files_do_not_open).to_owned(),
    };
    match free {
        Some(free) => say!(network_keeps_running_with_free, free = bytes(free), older),
        None => say!(network_keeps_running_and_new, older),
    }
}

pub(crate) fn taken_out(name: &str) -> String {
    say!(take_storage_name_off_list, name)
}

pub(crate) fn taken_out_safe(other: Option<&str>) -> String {
    let who = other.unwrap_or(say!(this_node));
    say!(who_has_every_file_so, who)
}

pub(crate) fn taken_out_lost(name: &str, alone: u64) -> String {
    say!(up_to_alone_of_what, alone = bytes(alone), name)
}

pub(crate) fn keep_them_open(other: Option<&str>) -> String {
    match other {
        Some(other) => say!(to_keep_them_open_wait, other),
        None => say!(to_keep_them_open).to_owned(),
    }
}

pub(crate) fn fewer(left: u32, now: u32) -> String {
    match left {
        0 => say!(validators_keep_every_file_from).to_owned(),
        left => say!(validators_will_delete_file_once, left, now),
    }
}

pub(crate) fn not_enough(free: u64) -> String {
    say!(this_node_has_free_free, free = bytes(free))
}

pub(crate) fn fetches(back: u64) -> String {
    say!(each_validator_fetches_files_it, back = bytes(back))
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

pub(crate) fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return say!(bytes_b, bytes);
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
        say!(next_in_blocks, length = self.length - self.into)
    }
}

pub(crate) fn refused(why: &str) -> String {
    format!("{}.", design::capital(design::clause(why)))
}

pub(crate) fn why_enough(stands: &Candidates) -> String {
    let (validators, enough) = (stands.validators, stands.enough);
    let has = match validators {
        1 => say!(network_has_one_validator).to_owned(),
        few if few < GOES_ON_WITH_ONE_AWAY as u64 => say!(network_has_few_validators, validators),
        _ => say!(network_has_validators, validators),
    };
    format!("{has} {}", say!(with_enough_network_goes_on, enough))
}

pub(crate) fn needs_no_vote(stands: &Candidates) -> String {
    let enough = stands.enough;
    let why = match stands.validators {
        1 => {
            let one = say!(one_validator_is_enough, enough);
            format!("{one} {}", say!(with_enough_network_goes_on, enough))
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

/// How often a line works and whose the computer that runs it becomes.
pub(crate) fn works_once(full: bool, asks: bool) -> &'static str {
    match (full, asks) {
        (false, false) => say!(line_works_once_first_computer),
        (false, true) => say!(line_works_once_and_asks),
        (true, false) => say!(line_works_once_in_next),
        (true, true) => say!(line_works_once_in_next_and_asks),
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

pub(crate) fn let_run_apps(network: &str, name: &str) -> String {
    say!(let_network_run_apps_on, network, name)
}

pub(crate) fn network_places(allowed: bool) -> &'static str {
    match allowed {
        true => say!(validators_can_run_it_there),
        false => say!(only_you_run_apps_there),
    }
}

/// What an app has its owner's yes to there: what it can do, and what it could once the network let it ask.
pub(crate) fn can(may: &[Capability], waits: &[Capability], runs: bool) -> Option<String> {
    let now = (!may.is_empty()).then(|| match runs {
        true => say!(it_can, powers = design::powers(may)),
        false => say!(once_it_runs_here_it, powers = design::powers(may)),
    });
    let later = (!waits.is_empty())
        .then(|| say!(once_network_allows_it_too, powers = design::powers(waits)));
    let said: Vec<String> = now.into_iter().chain(later).collect();
    (!said.is_empty()).then(|| said.join(" "))
}

pub(crate) fn lets(app: &May) -> String {
    let can = can(&app.may, &app.waits, app.runs);
    can.unwrap_or_else(|| say!(it_asks_to, asks = design::powers(&app.asks.powers)))
}

pub(crate) fn now_asks(asks: &[Capability]) -> String {
    say!(it_now_asks_to, asks = design::powers(asks))
}

pub(crate) fn more_ask(count: usize) -> String {
    say!(more_apps_ask, count)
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

pub(crate) fn no_longer_for_anyone(network: &str) -> String {
    say!(it_answers_everyone_in_network, network)
}

pub(crate) fn for_all_mine(others: &[String], has_agents: bool) -> String {
    match (others.is_empty(), has_agents) {
        (true, true) => say!(for_all_your_agents_new).to_owned(),
        (false, true) => {
            let others = design::listed(others);
            say!(for_all_your_agents_new_ones, others)
        }
        (false, false) => say!(for_others_and_for_all, others = design::listed(others)),
        (true, false) => say!(for_all_your_agents_you).to_owned(),
    }
}

pub(crate) fn for_named(names: &[String], has_agents: bool, network: &str) -> String {
    match (names.is_empty(), has_agents) {
        (false, _) => say!(for_names, names = design::listed(names)),
        (true, true) => say!(for_no_agent_yet).to_owned(),
        (true, false) => say!(for_no_agent_yet_once, network),
    }
}

/// Whom a program that is off answers once it is switched on, and what of what it asks for it has only
/// where it answers its owner's accounts alone.
pub(crate) fn once_on_for_anyone(network: &str, its_owners_alone: &[Capability]) -> String {
    let powers = design::powers(its_owners_alone);
    match powers.is_empty() {
        true => say!(once_on_for_everyone, network),
        false => say!(once_on_for_everyone_without, network, powers),
    }
}

pub(crate) fn once_on_for_all_mine(others: &[String]) -> String {
    match others.is_empty() {
        true => say!(once_on_for_all_yours).to_owned(),
        false => say!(once_on_for_all_yours_and, others = design::listed(others)),
    }
}

pub(crate) fn once_on_for_named(names: &[String]) -> String {
    match names.is_empty() {
        true => say!(once_on_for_you_alone).to_owned(),
        false => say!(once_on_for_names, names = design::listed(names)),
    }
}

/// Whom a program answers on a computer that is somebody else's.
pub(crate) fn for_whom(names: &[String], for_its_owner: bool) -> String {
    let named = design::listed(names);
    match (named.is_empty(), for_its_owner) {
        (true, true) => say!(for_its_owner_and_agents).to_owned(),
        (true, false) => say!(for_nobody_yet).to_owned(),
        (false, true) => say!(for_its_owner_and_names, named),
        (false, false) => say!(for_names, names = named),
    }
}

pub(crate) fn only_on(name: &str) -> String {
    say!(only_on_name, name)
}

pub(crate) fn cannot(name: &str, whys: &[String], is_here: bool) -> String {
    if whys.is_empty() {
        return say!(name_cannot_do_this_yet, name);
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
    say!(who_may_use_title_on, title, name)
}

pub(crate) fn left_out(name: &str) -> String {
    say!(agent_you_leave_out_cannot, name)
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
