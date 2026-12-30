//! Every sentence and status word the members screens show, once: the desk
//! and the phone both read them from here, and neither types one. Expo
//! types them inline in `app/(tabs)/members/index.tsx` and `[number].tsx`;
//! each cites its line. Where the two trees say a thing differently, each
//! word is named for where it shows.
use identity_contract::{Holder, NamedOp, Op};
use view::HelpSection;
use view::design::{self, capital};
use view::explorer;
use view::methods::PersonCheck;

use crate::activity::Signed;
use crate::member::Leaving;

pub(crate) const HELP: &[HelpSection] = &[HelpSection {
    title: crate::sentences::inviting_someone.english(),
    says: &[crate::sentences::press_your_name_and_invite.english()],
}];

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

fn check(check: PersonCheck) -> &'static str {
    match check {
        PersonCheck::Face => as_is!("Face ID"),
        PersonCheck::Finger => as_is!("Touch ID"),
        PersonCheck::Passkey => say!(passkey),
    }
}

pub(crate) fn approve_with(by: PersonCheck) -> String {
    say!(approve_with_check, check = check(by))
}

pub(crate) fn use_here(by: PersonCheck) -> String {
    say!(use_check_on_this_device, check = check(by))
}

pub(crate) fn what_takes(by: PersonCheck, on: bool) -> String {
    match on {
        true => say!(approving_takes_your_check, check = check(by)),
        false => say!(approving_would_take_your_check, check = check(by)),
    }
}

/// What turning the check on ends for somebody whose computers approve changes to the network.
pub(crate) fn computers_stop_approving(by: PersonCheck) -> String {
    say!(your_computers_can_approve_now, check = check(by))
}

/// Why the reader is asked to sign `op`, which gives their account the key of a device, or makes a key
/// that it has already one that approves.
pub(crate) fn let_this_device_approve(op: &[u8]) -> String {
    let label = match program::abi::decode::<Op>(op) {
        Ok(Op::AddGuard { label, .. }) => label,
        _ => None,
    };
    let what = match label {
        Some(device) => say!(let_device_approve_as_you, device),
        None => say!(let_another_device_approve).to_owned(),
    };
    format!("{what}\n{}", say!(it_asks_for_your_face_each_time))
}

pub(crate) fn device(index: usize) -> String {
    say!(device_index, index = index + 1)
}

pub(crate) fn added(at: u64) -> String {
    say!(added_at, at = design::day(at))
}

/// The network's name, none where its chain says none.
pub(crate) fn network(chain: &str) -> Option<&str> {
    Some(design::network_called(chain)).filter(|name| !name.is_empty())
}

pub(crate) fn acts_on(verb: &str, whom: &str) -> String {
    format!("{verb} {whom}")
}

pub(crate) fn asked_about(name: &str) -> String {
    say!(ask_me_about_name, name)
}

pub(crate) fn owners(network: &str) -> String {
    say!(owners_of_network, network)
}

pub(crate) fn not_in_use(to: Holder, name: &str) -> String {
    match to {
        Holder::Account(_) => say!(name_is_stopped_or_moved, name),
        Holder::Owners => say!(network_names_no_owners).into(),
    }
}

/// Each program once, with the ops of it: `Forge: Squash merge, Merge ask · Task: Set status`.
pub(crate) fn ops(ops: &[NamedOp]) -> String {
    let of_one = ops.chunk_by(|one, next| one.program == next.program);
    let said = of_one.map(|ops| {
        let named: Vec<String> = ops.iter().map(|op| capital(&op.spoken().0)).collect();
        let (_, program) = ops[0].spoken();
        format!("{program}: {}", named.join(", "))
    });
    said.collect::<Vec<_>>().join(" · ")
}

pub(crate) fn act(op: &NamedOp) -> String {
    let (op, program) = op.spoken();
    say!(op_in_program, op = capital(&op), program)
}

pub(crate) fn leaving(Leaving { agreed, needed }: Leaving) -> String {
    say!(removal_pending_agreed_of_needed, agreed, needed)
}
