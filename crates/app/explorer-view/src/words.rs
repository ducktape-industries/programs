//! The explorer's sentences, once: every sentence both designs show (the phone's are Expo's,
//! `src/network/words.ts`, mobile dev 266633c). A form's words live in `acting.rs`, and why a
//! program page lists no capability in `state.rs` (`Unlisted::sentence`).
use ::programs::{Change, NOTICE, Pending};
use view::methods::{Capability, Manifested};

use crate::decode::{ago, grouped, plural, scheme, short, size};
use crate::state::blob_kind;
use crate::suggest::Kind;
use crate::{Network, Note};

pub(crate) const READING_CHAIN: &str = "Reading the chain";
pub(crate) const READING_BLOCK: &str = "Reading the block";
pub(crate) const READING_TXS: &str = "Reading transactions";
pub(crate) const READING_TX: &str = "Reading the transaction";
pub(crate) const READING_ACCOUNTS: &str = "Reading accounts";
pub(crate) const READING_ACCOUNT: &str = "Reading the account";
pub(crate) const READING_ACTIVITY: &str = "Reading its activity";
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
pub(crate) const NO_COUNT: &str = "–";
pub(crate) const VIEW_ONLY: &str = "view only";
pub(crate) const NO_PARAMS: &str = "none";

pub(crate) fn built_from(source: &::programs::Provenance) -> String {
    use ::programs::Provenance;
    match source {
        Provenance::Commit(source) => {
            let commit = source.commit.get(..7).unwrap_or(&source.commit);
            format!("{}@{commit}", source.repo)
        }
        Provenance::Unstamped => "its code names no commit".into(),
        Provenance::Unread(why) => format!("not read: {why}"),
    }
}

pub(crate) const ALL_BLOCKS: &str = "All blocks →";
pub(crate) const ALL_TRANSACTIONS: &str = "All transactions →";

pub(crate) const NO_BLOCK_HERE: &str = "This node keeps no finalized block at this height.";
pub(crate) const NO_BLOCK_TRANSACTIONS: &str = "No transactions in this block.";
pub(crate) const NO_TRANSACTION: &str = "Transaction not found";
pub(crate) const NO_ACCOUNT_HERE: &str = "Identity holds no account by this number.";
pub(crate) const NO_ACTIVITY: &str = "No activity recorded.";
/// The press under an account's newest activity that reads the page past it.
pub(crate) const SHOW_OLDER: &str = "Show older";
pub(crate) const NEWER: &str = "Newer transactions";
pub(crate) const SHOW_NEWEST: &str = "Show newest";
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
pub(crate) const ADD: &str = "Add";
pub(crate) const CODE_ID: &str = "the code id";
pub(crate) const LINK: &str = "the link";
pub(crate) const LINK_COPIED: &str = "Link copied";
pub(crate) const COPIED: &str = "Copied";

pub(crate) fn entry_kind(listed: bool) -> &'static str {
    if listed { VIEW_ONLY } else { "program" }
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
    format!("← {}", previous.map_or(String::new(), grouped))
}

pub(crate) fn step_on(next: u64) -> String {
    format!("{} →", grouped(next))
}

pub(crate) fn recorded(transactions: u64) -> String {
    format!(
        "{} recorded",
        plural(transactions, "transaction", "transactions")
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
        true => first_up(VALIDATORS_VOTE),
        false => first_up(ANY_ACCOUNT),
    }
}

fn first_up(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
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

pub(crate) fn no_block(height: u64) -> String {
    format!("No block {}", grouped(height))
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

pub(crate) const TO_TRANSACTIONS: &str = "Transactions →";

pub(crate) fn transactions_read(read: u64, ended: bool, blocks: u64) -> String {
    match (ended, read) {
        (true, _) => transactions_in(read, blocks),
        (false, 0) => READING_TXS.into(),
        (false, _) => format!(
            "{} and more in {}",
            plural(read, "transaction", "transactions"),
            last_blocks(blocks)
        ),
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

pub(crate) fn key_line(account: &identity::Account, at: usize, signer: &[u8]) -> String {
    let key = &account.keys()[at];
    let label = key
        .label
        .clone()
        .unwrap_or_else(|| device(at).to_lowercase());
    format!(
        "#{} {label} · {} {}",
        account.number,
        scheme(key.scheme),
        short(signer)
    )
}

pub(crate) fn last_used(now: u64, last: Option<u64>) -> String {
    match last {
        Some(time) => format!("last used {} ago", ago(now, time)),
        None => "not used lately".into(),
    }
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
        Note::Copied(what) => format!("Copied {what}."),
        Note::Sent(words) | Note::Refused(words) => words.clone(),
    }
}

pub(crate) fn allows(capability: Capability) -> &'static str {
    match capability {
        Capability::Chain => "reads the chain: blocks, transactions and the node's status",
        Capability::Program => "asks programs questions and follows what they change",
        Capability::Op => "sends operations to the chain in your name",
        Capability::Invite => "mints invites with the node's key",
        Capability::Link => "opens links in a view or the browser; reads duck links as you",
        Capability::Blob => "reads blobs the node holds",
        Capability::Host => "knows the session: who you are, which chain, when it is on screen",
        Capability::Clock => "wakes on a timer",
        Capability::Clipboard => "reads and writes the clipboard",
        Capability::Notify => "posts notifications",
        Capability::Store => "keeps its own data on this device",
        Capability::Web => "shows web pages",
        Capability::Browse => "takes the web links the app opens",
        Capability::Live => {
            "sends and hears live streams in its program's rooms, as the program grants"
        }
        Capability::Camera => {
            "shows your camera's picture: the app draws it, the view never sees it"
        }
        Capability::Microphone => {
            "uses your microphone and speakers: the app records and plays, the view never hears it"
        }
        Capability::File => {
            "lets you pick files on this device: it sees their names and sizes, never where they are"
        }
        Capability::Artifact => "shows pages kept on the network, which the app draws",
        Capability::Socket => {
            "connects from this device to the hosts it names, once you said yes: nothing passes through the network"
        }
        Capability::Key => {
            "signs what it asks in your name, apart from any operation, when you press for it"
        }
        Capability::Voice => {
            "makes voice calls with your microphone and speakers: the app records and plays, the view never hears it"
        }
        Capability::Sound => "plays sound files on your speakers",
        Capability::Perf => {
            "sees what every open view costs this device: memory, work, bytes and calls"
        }
        Capability::Screen => {
            "shares your screen when you ask it to: the app captures and sends it, the view never sees it"
        }
        Capability::Recipient => {
            "on a server that carries many people's notices, tells each their own, reading only as each"
        }
        Capability::Session => {
            "plays live in its program's rooms: sends your moves and sees the room as the node running it signs it"
        }
        Capability::Lane => {
            "asks a node directly over its program's lanes, off the chain: what it asks and hears passes through no block"
        }
        Capability::Code => "hands the app texts to colour as code, a line at a time",
        Capability::Slot => {
            "fills the app's sidebar: sees which items your windows show and which notices you got"
        }
        Capability::Text => "asks the app how big runs of text draw, to lay out what it draws",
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
