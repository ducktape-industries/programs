//! The explorer's sentences, once: every sentence both designs show (the phone's are Expo's,
//! `src/network/words.ts`, mobile dev 266633c). A form's words live in `acting.rs`, and why a
//! program page lists no capability in `state.rs` (`Unlisted::sentence`).
use ::programs_contract::{Change, NOTICE, Pending};
use view::design;
use view::methods::{Manifested, TxPlace};
use view::wire::manifest::Manifest;

use crate::decode::{ago, grouped, scheme, short, size};
use crate::state::blob_kind;
use crate::suggest::Kind;
use crate::{Network, Note};

pub(crate) fn suggested(kind: Kind) -> &'static str {
    match kind {
        Kind::Account => say!(account_in_text),
        Kind::Program => say!(program_in_text),
        Kind::View => say!(view_in_text),
    }
}

pub(crate) const NO_VALUE: &str = "—";
pub(crate) const NO_COUNT: &str = "–";

pub(crate) fn built_from(source: &::programs_contract::Provenance) -> String {
    use ::programs_contract::Provenance;
    match source {
        Provenance::Commit(source) => {
            let commit = source.commit.get(..7).unwrap_or(&source.commit);
            format!("{}@{commit}", source.repo)
        }
        Provenance::Unstamped => say!(its_code_names_no_commit).into(),
        Provenance::Unread(why) => say!(not_read_why, why),
    }
}

// Under the transactions while the window does not reach the chain's start: where older ones are.

pub(crate) fn entry_kind(listed: bool) -> &'static str {
    if listed {
        say!(view_only)
    } else {
        say!(program)
    }
}

pub(crate) fn declares(manifest: &Manifest) -> String {
    match manifest.description.as_str() {
        "" => manifest.name.clone(),
        description => format!("{} · {description}", manifest.name),
    }
}

pub(crate) fn signed_by(name: &str, age: String) -> String {
    match name {
        "" => age,
        name => say!(by_name_age, name, age),
    }
}

pub(crate) fn code_size(blob: &Manifested, listed: bool) -> String {
    match &blob.view {
        Some(carried) if !listed => say!(
            size_of_code_carried_of,
            size = size(blob.size),
            carried = size(carried.size)
        ),
        _ => size(blob.size),
    }
}

pub(crate) fn block(height: u64) -> String {
    say!(block_height, height)
}

pub(crate) fn empty_run(oldest: u64, newest: u64) -> String {
    say!(
        oldest_to_newest_empty_blocks,
        oldest,
        newest,
        empty = newest - oldest + 1
    )
}

pub(crate) fn tx_count(transactions: u64) -> String {
    say!(transactions_tx, transactions)
}

pub(crate) fn age(now: u64, time: u64) -> String {
    say!(time_ago, time = ago(now, time))
}

pub(crate) fn min_width(pixels: u32) -> String {
    say!(pixels_px, pixels)
}

pub(crate) fn step_back(previous: Option<u64>) -> String {
    match previous {
        Some(height) => say!(previous_height, height),
        None => say!(previous).to_owned(),
    }
}

pub(crate) fn step_on(next: u64) -> String {
    say!(next_next, next)
}

pub(crate) fn recorded(transactions: u64) -> String {
    say!(transactions_recorded, transactions)
}

pub(crate) fn transactions(count: u64) -> String {
    say!(transactions_after_their_count, count)
}

pub(crate) fn this_year(transactions: u64) -> String {
    say!(transactions_this_year, transactions)
}

pub(crate) fn days_shown(weeks: u64) -> String {
    say!(transactions_day_last_weeks, weeks)
}

pub(crate) fn days_told(lately: &[u64], busiest: u64) -> String {
    let lately: Vec<String> = lately.iter().map(|count| grouped(*count)).collect();
    say!(
        last_lately_days_today_last,
        lately = lately.len(),
        join = lately.join(", "),
        busiest
    )
}

pub(crate) fn accounts_in_all(accounts: u64) -> String {
    say!(accounts_in_all, accounts)
}

pub(crate) fn account_wait(minutes: Option<u64>) -> String {
    match minutes {
        Some(minutes) => {
            say!(
                changes_by_account_wait_blocks_and_minutes,
                blocks = NOTICE,
                minutes
            )
        }
        None => say!(changes_by_account_wait_blocks, blocks = NOTICE),
    }
}

pub(crate) fn changed_by(fills_a_role: bool) -> String {
    match fills_a_role {
        true => design::capital(say!(validators_vote)),
        false => design::capital(say!(any_account)),
    }
}

pub(crate) fn code_words(code: &abi::BlobId) -> String {
    format!("{}:{}", blob_kind(code), short(code.digest()))
}

pub(crate) fn verb(change: &Change) -> &'static str {
    match change {
        Change::Set(_) => say!(set),
        Change::Remove(_) => say!(remove),
        Change::SetView(_) => say!(set_view),
        Change::RemoveView(_) => say!(remove_view),
        Change::SetHook(_) => say!(set_hook),
        Change::RemoveHook(_) => say!(remove_hook),
        Change::Publish { .. } => say!(publish),
        Change::Rename { .. } => say!(rename),
    }
}

pub(crate) fn does(change: &Change) -> String {
    let program = change.program();
    match change {
        Change::Set(_) => say!(set_program, program),
        Change::Remove(_) => say!(remove_name, name = program),
        Change::SetView(_) => say!(set_view_program, program),
        Change::RemoveView(_) => say!(remove_view_program, program),
        Change::SetHook(_) => say!(set_hook_program, program),
        Change::RemoveHook(_) => say!(remove_hook_program, program),
        Change::Publish { .. } => say!(publish_program, program),
        Change::Rename { .. } => say!(rename_program, program),
    }
}

pub(crate) fn scheduled_words(pending: &Pending, network: &Network) -> String {
    let at = grouped(pending.height);
    let Change::Set(entry) = &pending.change else {
        return say!(
            change_pending_at_block_at,
            change = does(&pending.change),
            at
        );
    };
    let now = network
        .programs
        .iter()
        .find(|running| running.program == entry.program);
    let params = match now {
        None => say!(new_program),
        Some(now) if now.params == entry.params => say!(params_unchanged),
        Some(_) => say!(params_changed),
    };
    say!(
        set_program_to_code_code,
        program = entry.program,
        code = code_words(&entry.code),
        at,
        params
    )
}

/// What a page says of a block the node does not have, by where its history starts.
pub(crate) fn absent_block(height: u64, unlisted_below: Option<u64>) -> (String, String) {
    match unlisted_below.filter(|from| height < *from) {
        Some(from) => (block(height), unindexed(from)),
        None => (
            say!(no_block_height, height),
            say!(this_node_keeps_no_finalized).to_owned(),
        ),
    }
}

pub(crate) fn absent_transaction(place: TxPlace, unlisted_below: Option<u64>) -> (String, String) {
    let TxPlace { height, position } = place;
    match unlisted_below.filter(|from| height < *from) {
        Some(from) => (say!(transaction_no_longer_kept).into(), unindexed(from)),
        None => (
            say!(transaction_not_found).into(),
            say!(this_node_keeps_no_transaction, position, height),
        ),
    }
}

pub(crate) fn sent_to(name: &str, program: &str) -> String {
    let program = abi::shown_name(program);
    say!(name_sent_to_program, name, program)
}

pub(crate) fn no_account(number: u64) -> String {
    say!(no_account_number, number)
}

pub(crate) fn nothing_called(name: &str) -> String {
    say!(nothing_called_name, name)
}

pub(crate) fn in_block(height: u64) -> String {
    say!(in_block_height, height)
}

pub(crate) fn device(index: usize) -> String {
    say!(device_index, index = index + 1)
}

pub(crate) fn transactions_to(program: &str) -> String {
    let program = abi::shown_name(program);
    say!(transactions_program, program)
}

pub(crate) fn block_every(block_time_ms: u64) -> String {
    say!(
        block_every_seconds,
        seconds = format_args!("{:.1}", block_time_ms as f64 / 1000.)
    )
}

pub(crate) fn next_in(blocks: u64) -> String {
    say!(next_in_blocks, blocks)
}

pub(crate) fn last_blocks(blocks: u64) -> String {
    say!(last_blocks, blocks)
}

pub(crate) fn transactions_in(count: u64, blocks: u64) -> String {
    say!(transactions_in_blocks, count, blocks = last_blocks(blocks))
}

pub(crate) fn no_transactions_in(blocks: u64) -> String {
    say!(no_transactions_in_blocks, blocks = last_blocks(blocks))
}

pub(crate) fn transactions_read(read: u64, ended: bool, blocks: u64) -> Option<String> {
    match (ended, read) {
        (_, 0) => None,
        (true, _) => Some(transactions_in(read, blocks)),
        (false, _) => Some(say!(
            transactions_and_more_in_blocks,
            read,
            blocks = last_blocks(blocks)
        )),
    }
}

pub(crate) fn validator(place: Option<usize>) -> String {
    match place {
        Some(place) => say!(validator_place, place = place + 1),
        None => say!(validator).into(),
    }
}

pub(crate) fn validator_key(key: &[u8]) -> String {
    say!(ed25519_key, key = short(key))
}

pub(crate) fn key_line(
    number: u64,
    account: Option<&identity_contract::Account>,
    signer: &[u8],
) -> String {
    let mut keys = account
        .iter()
        .flat_map(|account| account.keys())
        .enumerate();
    let Some((at, key)) = keys.find(|(_, key)| key.key == signer) else {
        return format!("#{number} · {}", short(signer));
    };
    let label = key
        .label
        .clone()
        .unwrap_or_else(|| say!(device_in_text, index = at + 1));
    format!(
        "#{number} {label} · {} {}",
        scheme(key.scheme),
        short(signer)
    )
}

pub(crate) fn last_used(now: u64, last: u64) -> String {
    say!(last_used_last_ago, last = ago(now, last))
}

pub(crate) fn unindexed(from: u64) -> String {
    say!(history_before_block_from_is, from)
}

pub(crate) fn note(note: &Note) -> String {
    match note {
        Note::NotFound(query) => say!(nothing_here_is_called_query, query),
        Note::NoSuchHash { listed_from, .. } => {
            let since = listed_from.filter(|from| *from > 0);
            match since {
                Some(from) => say!(
                    no_block_or_transaction_since,
                    from,
                    unindexed = unindexed(from)
                ),
                None => say!(no_block_or_transaction_has).into(),
            }
        }
        Note::Unlinked(route) => design::nothing_opened(route),
        Note::Sent(words) | Note::Refused(words) => words.clone(),
    }
}

pub(crate) fn send_to(program: &str) -> String {
    let program = abi::shown_name(program);
    say!(send_op_to_program, program)
}

/// What the field of an op says while it is empty.
pub(crate) fn op_hint() -> String {
    const EXAMPLE: &str = r#"{"rename": {"name": "harbor"}}"#;
    say!(example_hex_or_base64, example = EXAMPLE)
}

pub(crate) fn not_json(why: &str) -> String {
    say!(this_isnt_json_why, why)
}

pub(crate) fn nothing_runs_as(program: &str) -> String {
    say!(nothing_runs_as_program, program)
}

pub(crate) fn code_unread(program: &str, why: &str) -> String {
    say!(program_s_code_didnt_read, program, why)
}

pub(crate) fn code_not_held(program: &str) -> String {
    say!(this_node_doesnt_hold_program, program)
}

pub(crate) fn no_schema(program: &str) -> String {
    say!(program_s_code_carries_no, program)
}

pub(crate) fn bad_schema(program: &str) -> String {
    say!(program_s_schema_doesnt_read, program)
}

pub(crate) fn sent(title: &str) -> String {
    say!(sent_title, title)
}
