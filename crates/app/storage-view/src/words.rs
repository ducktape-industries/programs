//! What the screen says in more places than one, or that tests read back.
use view::design::bytes;
use view::prelude::*;

pub(crate) const COUNTING: Words = crate::sentences::older_files_are_still_being;

/// When validators delete a file, as the answer to that.
pub(crate) fn once(copies: u32) -> String {
    match copies {
        0 => say!(never_validators_keep_every_file).to_owned(),
        1 => say!(n1_storage_has_it).to_owned(),
        copies => say!(copies_storages_have_it, copies),
    }
}

/// The rule as a title or the start of a line.
pub(crate) fn rule(copies: u32) -> String {
    match copies {
        0 => say!(validators_keep_every_file).to_owned(),
        copies => say!(validators_delete_file_once, copies),
    }
}

/// What changes with a rule of `copies` in place of `now`.
pub(crate) fn becomes(copies: u32, now: u32) -> String {
    match (copies, now) {
        (0, _) => say!(validators_keep_every_file_from).to_owned(),
        (copies, 0) => format!("{}.", rule(copies)),
        (left, now) => say!(validators_will_delete_file_once, left, now),
    }
}

fn stays(copies: u32) -> String {
    match copies {
        0 => say!(deleting_stays_as_none_now).to_owned(),
        copies => say!(deleting_stays_as_copies_now, copies),
    }
}

/// What the people asked to add a storage read of it, a line each, the first over all they see of it.
pub(crate) fn asks_to_add(
    name: &str,
    kind: &str,
    computer: &str,
    (now, copies): (u32, Option<u32>),
    is_the_only_one: bool,
) -> String {
    let mut lines = vec![
        say!(adds_storage_name, name),
        say!(kind_is_run_by_computer, kind, computer),
        copies.map_or_else(|| stays(now), |copies| becomes(copies, now)),
    ];
    let is_enough = is_the_only_one & (copies == Some(1));
    lines.extend(is_enough.then(|| say!(with_one_storage_losing_it).to_owned()));
    lines.push(say!(storage_can_be_taken_out_again).to_owned());
    lines.join("\n")
}

pub(crate) fn update_first(programs: &[String]) -> String {
    let names = programs.iter().map(|program| design::program_name(program));
    let names = names.collect::<Vec<_>>().join(", ");
    say!(names_still_reads_files_in, names, count = programs.len())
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

pub(crate) fn taken_out_lost(name: &str, alone: u64) -> String {
    say!(up_to_alone_of_what, alone = bytes(alone), name)
}

pub(crate) fn keep_them_open(other: Option<&str>) -> String {
    match other {
        Some(other) => say!(to_keep_them_open_wait, other),
        None => say!(to_keep_them_open).to_owned(),
    }
}

pub(crate) fn not_enough(free: u64) -> String {
    say!(this_node_has_free_free, free = bytes(free))
}

pub(crate) fn fetches(back: u64) -> String {
    say!(each_validator_fetches_files_it, back = bytes(back))
}
