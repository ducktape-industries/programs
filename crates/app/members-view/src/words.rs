//! Every sentence and status word the members screens show, once: the desk
//! and the phone both read them from here, and neither types one. Expo
//! types them inline in `app/(tabs)/members/index.tsx` and `[number].tsx`;
//! each cites its line. Where the two trees say a thing differently, each
//! word is named for where it shows.
use view::{design, explorer};

use crate::activity::Signed;

pub(crate) fn managed_where(harnessed: bool) -> &'static str {
    match harnessed {
        true => say!(its_manager_renames_suspends_or_revokes),
        false => say!(its_manager_renames_suspends_or),
    }
}

pub(crate) fn no_match(is_filtered: bool, only: Option<&str>) -> String {
    match (is_filtered, only) {
        (false, Some(group)) => say!(no_group_on_this_network, group),
        (true, Some(group)) => say!(no_group_have_this_name, group),
        (_, None) => say!(no_account_has_this_name).to_owned(),
    }
}

pub(crate) fn accounts(count: u64) -> String {
    say!(accounts, count)
}

pub(crate) fn counted(label: &str, count: Option<u64>) -> String {
    match count {
        Some(count) => format!("{label} {count}"),
        None => label.to_owned(),
    }
}

pub(crate) fn matching(found: usize, goes_on: bool) -> String {
    match (found, goes_on) {
        (found, false) => say!(accounts_match, found),
        (found, true) => say!(found_or_more_accounts_match, found),
    }
}

pub(crate) fn device_key(short: &str) -> String {
    say!(key_short, short = design::spelled(short))
}

pub(crate) fn account_title(number: u64) -> String {
    say!(account_number, number)
}

pub(crate) fn no_account(number: u64) -> String {
    say!(no_account_number, number)
}

/// Where the Explorer has what an account sent.
pub(crate) fn place(signed: &Signed) -> String {
    let number = say!(block_place, place = design::grouped(signed.height));
    format!("{number} · {}", signed.position)
}

/// The name its link is read by: what was sent, whether it applied, and where the Explorer has it.
pub(crate) fn opens(signed: &Signed) -> String {
    let (sent, applied) = (&signed.title, explorer::verdict(signed.applied));
    let frame = format!("{sent}, {applied}, {}", place(signed));
    say!(open_frame_in_explorer, frame)
}

pub(crate) fn account(number: u64) -> String {
    say!(account_number_in_text, number)
}

pub(crate) fn account_on(number: u64, network: &str) -> String {
    say!(account_number_on_network, number, network)
}

pub(crate) fn devices(count: usize) -> String {
    say!(count_of_devices, count)
}

pub(crate) fn agent(number: u64) -> String {
    say!(account_agent, account = account(number))
}

pub(crate) fn device(index: usize) -> String {
    say!(device_index, index = index + 1)
}

pub(crate) fn added(at: u64) -> String {
    say!(added_at, at = design::day(at))
}

pub(crate) fn group_title(id: u64) -> String {
    say!(group_id, id)
}

pub(crate) fn policy_title(id: u64) -> String {
    say!(policy_id, id)
}
