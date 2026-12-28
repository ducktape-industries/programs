//! The explorer's sentences, once: every sentence both designs show (the phone's are Expo's,
//! `src/network/words.ts`, mobile dev 266633c). A form's words live in `acting.rs`, and why a
//! program page lists no capability in `state.rs` (`Unlisted::sentence`).
use ::programs_contract::{Change, NOTICE, Pending};
use view::design;
use view::methods::Manifested;
use view::wire::manifest::Manifest;

use crate::decode::{ago, grouped, plural, scheme, short, size};
use crate::state::blob_kind;
use crate::suggest::Kind;
use crate::{Network, Note};

pub(crate) const READING_CHAIN: &str = "Reading the chain";
pub(crate) const READING_BLOCK: &str = "Reading the block";
pub(crate) const READING_TXS: &str = "Reading transactions";
pub(crate) const READING_TX: &str = "Reading the transaction";
pub(crate) const READING_OPERATION: &str = "Reading the operation";
pub(crate) const READING_ACCOUNTS: &str = "Reading accounts";
pub(crate) const READING_ACCOUNT: &str = "Reading the account";
pub(crate) const READING_ACTIVITY: &str = "Reading the activity";
pub(crate) const READING_ROLE: &str = "Reading the programs role";
pub(crate) const READING_CODE: &str = "Reading the code";

pub(crate) const SEARCH: &str = "Search the chain";
pub(crate) const SEARCH_HINT: &str = "Search by height, hash, account or program";
pub(crate) const SUGGESTIONS: &str = "Suggestions";

pub(crate) fn suggested(kind: Kind) -> &'static str {
    match kind {
        Kind::Account => "account",
        Kind::Program => "program",
        Kind::View => "view",
    }
}

pub(crate) const NO_VALUE: &str = "—";
pub(crate) const BLOCK_TIME: &str = "Block time";
pub(crate) const NEXT_EPOCH: &str = "Next epoch";
pub(crate) const RECORDED: &str = "recorded";
pub(crate) const NO_COUNT: &str = "–";
pub(crate) const VIEW_ONLY: &str = "view only";
pub(crate) const NO_PARAMS: &str = "none";

pub(crate) fn built_from(source: &::programs_contract::Provenance) -> String {
    use ::programs_contract::Provenance;
    match source {
        Provenance::Commit(source) => {
            let commit = source.commit.get(..7).unwrap_or(&source.commit);
            format!("{}@{commit}", source.repo)
        }
        Provenance::Unstamped => "its code names no commit".into(),
        Provenance::Unread(why) => format!("not read: {why}"),
    }
}

pub(crate) const ALL_BLOCKS: &str = "All blocks";
pub(crate) const ALL_TRANSACTIONS: &str = "All transactions";

const NO_BLOCK_HERE: &str = "This node keeps no finalized block at this height.";
pub(crate) const NO_BLOCK_TRANSACTIONS: &str = "No transactions in this block.";
pub(crate) const NO_TRANSACTION: &str = "Transaction not found";
pub(crate) const BLOCKED: &str = "Blocked";
pub(crate) const NO_ACCOUNT_HERE: &str = "No account has this number.";
pub(crate) const NO_ACTIVITY: &str = "No activity recorded.";
/// The press under an account's newest activity that reads the page past it.
pub(crate) const SHOW_OLDER: &str = "Show older";
// Under the transactions while the window does not reach the chain's start: where older ones are.
pub(crate) const OLDER_TRANSACTIONS: &str = "Older transactions: open a block or search a hash.";
pub(crate) const NO_PROGRAM_HERE: &str = "The programs role runs and lists nothing by this name.";
pub(crate) const RUNS_NOTHING: &str = "The programs role of this network runs nothing yet.";
pub(crate) const NOTHING_SCHEDULED: &str = "Nothing is scheduled against the programs role.";
pub(crate) const NOTHING_SCHEDULED_FOR_IT: &str = "Nothing is scheduled for it.";
pub(crate) const OPEN_TO_ACCOUNTS: &str = "Any account changes a program that fills no role. Only the validators' vote changes a role's program.";
pub(crate) const VALIDATORS_VOTE: &str = "validators' vote";
pub(crate) const ANY_ACCOUNT: &str = "any account";
pub(crate) const BY_VOTE: &str = "by vote";
pub(crate) const WAITS_TO_LAND: &str = "due, waits to land";
pub(crate) const ADD: &str = "Add";
pub(crate) const OPEN_DM: &str = "Open DM";
pub(crate) const LINK_COPIED: &str = "Link copied";

pub(crate) fn entry_kind(listed: bool) -> &'static str {
    if listed { "View only" } else { "Program" }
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
        name => format!("by {name}, {age}"),
    }
}

pub(crate) fn code_size(blob: &Manifested, listed: bool) -> String {
    match &blob.view {
        Some(carried) if !listed => format!(
            "{} of code, {} of it the view",
            size(blob.size),
            size(carried.size)
        ),
        _ => size(blob.size),
    }
}

pub(crate) fn block(height: u64) -> String {
    format!("Block {}", grouped(height))
}

pub(crate) fn empty_run(oldest: u64, newest: u64) -> String {
    format!(
        "{}–{} · {} empty blocks",
        grouped(oldest),
        grouped(newest),
        grouped(newest - oldest + 1)
    )
}

pub(crate) fn tx_count(transactions: u64) -> String {
    format!("{} tx", grouped(transactions))
}

pub(crate) fn age(now: u64, time: u64) -> String {
    format!("{} ago", ago(now, time))
}

pub(crate) fn min_width(pixels: u32) -> String {
    format!("{pixels} px")
}

pub(crate) fn step_back(previous: Option<u64>) -> String {
    match previous {
        Some(height) => format!("Previous {}", grouped(height)),
        None => "Previous".to_owned(),
    }
}

pub(crate) fn step_on(next: u64) -> String {
    format!("Next {}", grouped(next))
}

pub(crate) fn recorded(transactions: u64) -> String {
    format!(
        "{} recorded",
        plural(transactions, "transaction", "transactions")
    )
}

pub(crate) const TODAY: &str = "Today";

pub(crate) fn transactions(count: u64) -> &'static str {
    match count {
        1 => "transaction",
        _ => "transactions",
    }
}

pub(crate) fn this_year(transactions: u64) -> String {
    format!("{} this year", grouped(transactions))
}

pub(crate) fn days_shown(weeks: u64) -> String {
    format!(
        "Transactions a day, the last {}",
        plural(weeks, "week", "weeks")
    )
}

pub(crate) fn days_told(lately: &[u64], busiest: u64) -> String {
    let lately: Vec<String> = lately.iter().map(|count| grouped(*count)).collect();
    format!(
        "The last {} days, today last: {}. The busiest day here: {}",
        lately.len(),
        lately.join(", "),
        grouped(busiest)
    )
}

pub(crate) fn tx_recorded(accounts: u64) -> String {
    format!("{} · tx recorded", grouped(accounts))
}

pub(crate) fn account_wait(minutes: Option<u64>) -> String {
    match minutes {
        Some(minutes) => {
            format!("changes by an account wait {NOTICE} blocks (about {minutes} min)")
        }
        None => format!("changes by an account wait {NOTICE} blocks"),
    }
}

pub(crate) fn changed_by(fills_a_role: bool) -> String {
    match fills_a_role {
        true => design::capital(VALIDATORS_VOTE),
        false => design::capital(ANY_ACCOUNT),
    }
}

pub(crate) fn code_words(code: &abi::BlobId) -> String {
    format!("{}:{}", blob_kind(code), short(code.digest()))
}

pub(crate) fn scheduled_words(pending: &Pending, network: &Network) -> String {
    let at = grouped(pending.height);
    let Change::Set(entry) = &pending.change else {
        return format!(
            "{} {} at block {at}",
            pending.change.verb(),
            pending.change.program()
        );
    };
    let now = network
        .programs
        .iter()
        .find(|running| running.program == entry.program);
    let params = match now {
        None => "a new program",
        Some(now) if now.params == entry.params => "params unchanged",
        Some(_) => "params changed",
    };
    format!(
        "Set {} to code {} at block {at} · {params}",
        entry.program,
        code_words(&entry.code)
    )
}

/// What a page says of a block the node does not have, by where its history starts.
pub(crate) fn absent_block(height: u64, unlisted_below: Option<u64>) -> (String, String) {
    match unlisted_below.filter(|from| height < *from) {
        Some(from) => (block(height), unindexed(from)),
        None => (
            format!("No block {}", grouped(height)),
            NO_BLOCK_HERE.to_owned(),
        ),
    }
}

pub(crate) fn no_transaction_at(height: u64, position: u32) -> String {
    format!(
        "This node keeps no transaction at position {position} of block {}.",
        grouped(height)
    )
}

pub(crate) fn no_account(number: u64) -> String {
    format!("No account #{number}")
}

pub(crate) fn nothing_called(name: &str) -> String {
    format!("Nothing called {name}")
}

pub(crate) fn in_block(height: u64) -> String {
    format!("In block {}", grouped(height))
}

pub(crate) fn device(index: usize) -> String {
    format!("Device {}", index + 1)
}

pub(crate) fn transactions_to(program: &str) -> String {
    let program = abi::shown_name(program);
    format!("Transactions · {program}")
}

pub(crate) fn block_every(block_time_ms: u64) -> String {
    format!("Block every {:.1} s", block_time_ms as f64 / 1000.)
}

pub(crate) fn next_in(blocks: u64) -> String {
    format!("Next in {}", plural(blocks, "block", "blocks"))
}

pub(crate) fn last_blocks(blocks: u64) -> String {
    format!("the last {}", plural(blocks, "block", "blocks"))
}

pub(crate) fn transactions_in(count: u64, blocks: u64) -> String {
    format!(
        "{} in {}",
        plural(count, "transaction", "transactions"),
        last_blocks(blocks)
    )
}

pub(crate) fn no_transactions_in(blocks: u64) -> String {
    format!("No transactions in {}.", last_blocks(blocks))
}

pub(crate) const TO_TRANSACTIONS: &str = "Transactions";

pub(crate) fn transactions_read(read: u64, ended: bool, blocks: u64) -> Option<String> {
    match (ended, read) {
        (true, _) => Some(transactions_in(read, blocks)),
        (false, 0) => None,
        (false, _) => Some(format!(
            "{} and more in {}",
            plural(read, "transaction", "transactions"),
            last_blocks(blocks)
        )),
    }
}

pub(crate) fn validator(place: Option<usize>) -> String {
    match place {
        Some(place) => format!("validator {}", place + 1),
        None => "validator".into(),
    }
}

pub(crate) fn validator_key(key: &[u8]) -> String {
    format!("ed25519 {}", short(key))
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
        .unwrap_or_else(|| device(at).to_lowercase());
    format!(
        "#{number} {label} · {} {}",
        scheme(key.scheme),
        short(signer)
    )
}

pub(crate) const NOT_USED_LATELY: &str = "not used lately";

pub(crate) fn last_used(now: u64, last: u64) -> String {
    format!("last used {} ago", ago(now, last))
}

pub(crate) fn unindexed(from: u64) -> String {
    format!(
        "History before block {} is not indexed on this node.",
        grouped(from)
    )
}

pub(crate) fn note(note: &Note) -> String {
    match note {
        Note::NotFound(query) => format!("Nothing here is called “{query}”."),
        Note::NoSuchHash { listed_from, .. } => {
            let since = listed_from.filter(|from| *from > 0);
            match since {
                Some(from) => format!(
                    "No block or transaction since block {} has this hash. {}",
                    grouped(from),
                    unindexed(from)
                ),
                None => "No block or transaction has this hash.".into(),
            }
        }
        Note::Unlinked(route) => format!("This link names nothing the Explorer shows: {route}"),
        Note::Sent(words) | Note::Refused(words) => words.clone(),
    }
}

pub(crate) const SEND_AN_OP: &str = "Send an op";
pub(crate) const SEND: &str = "Send";
pub(crate) const OP: &str = "Op";
pub(crate) const OP_HINT: &str = "JSON as network_schema shows it, or hex, or base64";
pub(crate) const READING_OP: &str = "Reading the op";
pub(crate) const NOT_AN_OP: &str = "This reads as neither JSON, hex nor base64.";

pub(crate) fn send_to(program: &str) -> String {
    let program = abi::shown_name(program);
    format!("Send an op to {program}")
}

pub(crate) fn not_json(why: &str) -> String {
    format!("This isn't JSON: {why}.")
}

pub(crate) fn nothing_runs_as(program: &str) -> String {
    format!("Nothing runs as {program}.")
}

pub(crate) fn code_unread(program: &str, why: &str) -> String {
    format!("{program}'s code didn't read: {why}")
}

pub(crate) fn code_not_held(program: &str) -> String {
    format!(
        "This node doesn't hold {program}'s code, so the op can't be read as JSON; send it as hex or base64."
    )
}

pub(crate) fn no_schema(program: &str) -> String {
    format!("{program}'s code carries no schema, so it takes an op as hex or base64.")
}

pub(crate) fn bad_schema(program: &str) -> String {
    format!("{program}'s schema doesn't read, so it takes an op as hex or base64.")
}

pub(crate) fn sent(title: &str) -> String {
    format!("Sent: {title}")
}
