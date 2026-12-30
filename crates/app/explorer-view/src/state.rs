//! What Explorer keeps beside its pages: where it is, what it read of the chain and the network,
//! who reads. Rows are the programs' own types, worded only when drawn (`ui/`).
use std::collections::BTreeMap;

use identity_contract::Account;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::{Accounts, Counts, Found, Holder, Principal};
use view::borsh_bytes;
use view::design::Pages;
use view::design::wanted::Wanted;
use view::faces::Wearer;
use view::prelude::*;

use crate::account::OpenAccount;
use crate::accounts::AccountList;
use crate::acting::{Changing, Form, Reader};
use crate::block::OpenBlock;
use crate::chain::Chain;
use crate::decode::short;
use crate::program::OpenProgram;
use crate::sent::OpenSent;
use crate::tx::OpenTx;
use crate::txs::{Sight, Txs};

/// Where the explorer is: a list under a tab, or one thing opened from it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    #[default]
    Overview,
    Blocks,
    Block(u64),
    Transactions(Option<String>),
    /// one transaction, by its place; and by the account that sent it, whose record of it
    /// stands once no node has its block
    Tx {
        height: u64,
        position: u32,
        #[serde(default)]
        by: Option<u64>,
    },
    Accounts,
    Account(u64),
    /// what one account sent one program
    Sent {
        account: u64,
        program: String,
    },
    Programs,
    /// one program, or one view-only entry, by name
    Program(String),
}

impl Route {
    /// This page's tail after `duck://<chain>/explorer/`, which
    /// [`Route::from_path`] reads back.
    pub fn path(&self) -> String {
        match self {
            Route::Overview => String::new(),
            Route::Blocks => "blocks".into(),
            Route::Block(height) => format!("block/{height}"),
            Route::Transactions(None) => "txs".into(),
            Route::Transactions(Some(program)) => format!("txs/{program}"),
            Route::Tx {
                height,
                position,
                by: None,
            } => format!("tx/{height}/{position}"),
            Route::Tx {
                height,
                position,
                by: Some(account),
            } => format!("account/{account}/tx/{height}/{position}"),
            Route::Accounts => "accounts".into(),
            Route::Account(number) => format!("account/{number}"),
            Route::Sent { account, program } => format!("account/{account}/to/{program}"),
            Route::Programs => "programs".into(),
            Route::Program(name) => format!("program/{name}"),
        }
    }

    /// The page a link's tail names, if it names one.
    pub fn from_path(path: &str) -> Option<Route> {
        let named = |tab: &str| path.strip_prefix(tab).filter(|name| !name.is_empty());
        if let Some(program) = named("txs/") {
            return Some(Route::Transactions(Some(program.to_owned())));
        }
        if let Some(name) = named("program/") {
            return Some(Route::Program(name.to_owned()));
        }
        if let Some((account, program)) = named("account/").and_then(|path| path.split_once("/to/"))
        {
            return Some(Route::Sent {
                account: ducklink::number(account)?,
                program: Some(program.to_owned()).filter(|program| !program.is_empty())?,
            });
        }
        let tx = |height: &str, position: &str, by: Option<u64>| {
            Some(Route::Tx {
                height: ducklink::number(height)?,
                position: ducklink::number(position)?.try_into().ok()?,
                by,
            })
        };
        let parts: Vec<&str> = path.split('/').collect();
        Some(match parts.as_slice() {
            [""] => Route::Overview,
            ["blocks"] => Route::Blocks,
            ["block", height] => Route::Block(ducklink::number(height)?),
            ["txs"] => Route::Transactions(None),
            ["tx", height, position] => tx(height, position, None)?,
            ["accounts"] => Route::Accounts,
            ["account", number] => Route::Account(ducklink::number(number)?),
            ["account", number, "tx", height, position] => {
                tx(height, position, Some(ducklink::number(number)?))?
            }
            ["programs"] => Route::Programs,
            _ => return None,
        })
    }

    /// A tab's own list: the root a page opened from it returns to.
    pub(crate) fn listed(&self) -> bool {
        matches!(
            self,
            Route::Overview
                | Route::Blocks
                | Route::Transactions(None)
                | Route::Accounts
                | Route::Programs
        )
    }

    /// The tab this page sits under.
    pub(crate) fn tab(&self) -> usize {
        match self {
            Route::Overview => 0,
            Route::Blocks | Route::Block(_) => 1,
            Route::Transactions(_) | Route::Tx { .. } => 2,
            Route::Accounts | Route::Account(_) | Route::Sent { .. } => 3,
            Route::Programs | Route::Program(_) => 4,
        }
    }

    pub(crate) fn list(&self) -> Route {
        match self.tab() {
            0 => Route::Overview,
            1 => Route::Blocks,
            2 => Route::Transactions(None),
            3 => Route::Accounts,
            _ => Route::Programs,
        }
    }
}

/// A blob id as `blob.*` asks spell it: `sha256:<hex>` or `sha1:<hex>`.
pub(crate) fn blob_ref(id: &abi::BlobId) -> String {
    format!("{}:{}", blob_kind(id), abi::hex(id.digest()))
}

/// The digest a blob id names, by its name in a `blob.*` ask.
pub(crate) fn blob_kind(id: &abi::BlobId) -> &'static str {
    match id {
        abi::BlobId::Sha256(_) => "sha256",
        abi::BlobId::Sha1(_) => "sha1",
    }
}

/// A 32-byte hash as 64 hex digits, `0x` allowed.
pub(crate) fn hash_of(text: &str) -> Option<[u8; 32]> {
    let text = text.trim_start_matches("0x");
    if text.len() != 64 {
        return None;
    }
    design::unhex(text)?.try_into().ok()
}

/// A listing once its first page has landed; until then its refusal, or
/// `None` while it is on its way.
pub(crate) fn landed<T, V>(listing: &Paged<T, V>) -> Result<&Paged<T, V>, Option<Error>> {
    if let Some(refusal) = listing.failed().cloned() {
        return Err(Some(refusal));
    }
    if listing.is_loading() {
        return Err(None);
    }
    Ok(listing)
}

/// What the programs role runs, lists and will change, and who may change it,
/// as it answers them at its own height.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Network {
    #[serde(default)]
    pub height: u64,
    #[serde(with = "borsh_bytes")]
    pub programs: Vec<programs_contract::Entry>,
    /// the view-only entries: a name and its view's code, no program behind it
    #[serde(with = "borsh_bytes")]
    pub views: Vec<programs_contract::View>,
    #[serde(with = "borsh_bytes")]
    pub changes: Vec<programs_contract::Pending>,
    /// the programs the kernel tells of every frame
    pub hooks: Vec<String>,
    /// the programs bound to the roles the kernel calls
    #[serde(with = "borsh_bytes")]
    pub roles: Option<abi::Roles>,
}

/// Who holds each program's name and whose word changes it (`schedule_view::held`), and the teams,
/// ownership's groups, among them by number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changers {
    pub of: BTreeMap<String, schedule_view::Held>,
    pub teams: BTreeMap<u64, Team>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Team {
    pub name: String,
    pub members: Vec<u64>,
}

/// The page a link named by a hash (`block/<hash>`, `tx/<hash>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Linked {
    Block,
    Tx,
}

/// The line under the bar: what a search, a link or a refused copy came to. Worded
/// when drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Note {
    /// a search that names nothing here
    NotFound(String),
    /// a hash nothing here has: searched for (`link` none), or named by a
    /// block or transaction link
    NoSuchHash {
        listed_from: Option<u64>,
        link: Option<Linked>,
    },
    /// a link whose path names no page
    Unlinked(String),
    /// an op the node took, in words
    Sent(String),
    /// a read refused (`design::sentence`), or a write that did not land
    /// (`design::failure`)
    Refused(String),
}

impl Note {
    /// It says why a link opened nothing: a page of the phone, and in a window a line that stays until
    /// the reader goes on, since nothing else there says it.
    pub(crate) fn is_of_a_link(&self) -> bool {
        matches!(
            self,
            Note::Unlinked(_) | Note::NoSuchHash { link: Some(_), .. }
        )
    }
}

/// What belongs to the page on show alone, and goes with it as another opens.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Here {
    pub(crate) note: Option<Note>,
    /// the list the arrows are in, and the row they are on
    #[serde(skip)]
    pub(crate) cursor: Option<(&'static str, usize)>,
    /// the phone's root title row is the search field (the Expo header's
    /// search), not the title
    #[serde(skip)]
    pub(crate) searching: bool,
    /// the text entered while its names were still being looked up
    #[serde(skip)]
    pub(crate) entered: Option<String>,
    /// the hash being looked up, by a search or a link
    #[serde(skip)]
    pub(crate) finding: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) copying: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    /// the phone's sheet over the page, if one is open
    #[serde(skip)]
    pub(crate) sheet: Option<Sheet>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Explorer {
    /// The view's one route model in both designs (Expo's `Stack`): the
    /// tab's list at the root, each page opened from it pushed over it, a
    /// block's steps replacing the top. The phone draws the top alone, Back
    /// popping one; the desktop, with no Back, draws the top under its tab
    /// bar and keeps no page between it and the root (`go`).
    pub(crate) pages: Pages<Route>,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    #[serde(skip)]
    pub(crate) arrived: design::Told,
    #[serde(skip)]
    pub(crate) suggesting: design::Told,
    /// the search field, as typed
    pub(crate) search: TextField,
    #[serde(default)]
    pub(crate) here: Here,
    /// the session's chain id (`<label>#<salt>`), which links are minted in
    pub(crate) session_chain: String,
    pub(crate) status: Loadable<NodeStatus>,
    pub(crate) chain: Chain,
    #[serde(skip)]
    pub(crate) accounts: Accounts,
    #[serde(skip)]
    pub(crate) counts: Counts,
    #[serde(skip)]
    pub(crate) found: Found,
    pub(crate) validators: Reread<Vec<Vec<u8>>>,
    pub(crate) network: Reread<Network>,
    /// what each running program's code says it was built from, read once Programs is on show
    #[serde(skip)]
    pub(crate) built: Reread<Vec<programs_contract::Built>>,
    /// who holds and who changes each program, read once Programs is on show
    #[serde(skip)]
    pub(crate) changers: Reread<Changers>,
    /// the page each kind of thing was last opened on, kept so that going back draws it at once
    #[serde(skip)]
    pub(crate) account_list: Option<Entity<AccountList>>,
    #[serde(skip)]
    pub(crate) open_account: Option<Entity<OpenAccount>>,
    #[serde(skip)]
    pub(crate) open_sent: Option<Entity<OpenSent>>,
    #[serde(skip)]
    pub(crate) open_block: Option<Entity<OpenBlock>>,
    #[serde(default)]
    pub(crate) open_tx: Option<Entity<OpenTx>>,
    #[serde(skip)]
    pub(crate) hearing_tx: Option<Subscription>,
    #[serde(skip)]
    pub(crate) open_program: Option<Entity<OpenProgram>>,
    #[serde(skip)]
    pub(crate) txs: Option<Entity<Txs>>,
    #[serde(skip)]
    pub(crate) sight: Wanted<Sight>,
    #[serde(skip)]
    pub(crate) pulling: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) heads: Option<Task<()>>,
    /// the newest head `chain.heads` announced; the status moves to it
    /// when the page that reaches it lands (`pull`), not before
    #[serde(skip)]
    pub(crate) head: Head,
    /// the status read again while the one on screen stays
    #[serde(skip)]
    pub(crate) rereading_status: Option<Task<()>>,
    /// the scroll of the list drawn as a window (`ui::Rows::shown`): one
    /// list at a time, as `cursor`; a page opens at its top (`go`)
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
    /// where the list of transactions stands on one page (`ui::phone`): read
    /// and never asked to move, so a page gone back to stands where it was left
    #[serde(skip)]
    pub(crate) phone_rows: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) suggested: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) suggestions_in_sight: Wanted<usize>,
    /// the page each tab showed last, which an arrow onto the tab opens
    /// again (→ then ← comes back to the block it left); `None`, the tab's
    /// own list. Kept with `route`, so a restored view comes back the same.
    pub(crate) left: [Option<Route>; 5],
    #[serde(skip)]
    pub(crate) reader: Reader,
    /// whose words the form holds
    #[serde(skip)]
    pub(crate) whose: view::Whose,
    #[serde(skip)]
    pub(crate) form: Option<Entity<Form>>,
    /// the change to what the network runs that is out, one at a time whoever reads
    #[serde(skip)]
    pub(crate) changing: Option<Changing>,
    #[serde(skip)]
    pub(crate) schemas: crate::sending::Schemas,
    #[serde(skip)]
    pub(crate) rooms: view::Seat,
}

/// A sheet the phone opens over the Programs page (Expo `programs.tsx`);
/// a form is `Explorer::form`, as on the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    Add,
    /// one program's or view-only entry's sheet: its page, its
    /// transactions, the reader's presses on it
    Program(String),
}

impl Explorer {
    pub(crate) fn wearer(&self, account: &Account) -> Wearer {
        self.accounts.faces().of(account.number)
    }

    pub(crate) fn signer(&self, key: &[u8]) -> Wearer {
        match self.holder(key) {
            Holder::Account(number) => self.accounts.faces().of(number),
            Holder::Coming => Wearer::unknown(),
            Holder::Nobody => Wearer::nobody(short(key)),
        }
    }

    pub(crate) fn spoken(&self, number: u64) -> String {
        let account = Principal::Account(number);
        self.accounts.names().spoken(&account)
    }

    pub(crate) fn name_of(&self, number: u64) -> String {
        let account = Principal::Account(number);
        self.accounts.names().member(&account)
    }

    pub(crate) fn called(&self, account: &Account) -> String {
        match account.kind() {
            identity_contract::Kind::Foreign { .. } => self.name_of(account.number),
            _ => account.card.name.clone(),
        }
    }

    /// None until a session names one.
    pub(crate) fn network_label(&self) -> Option<&str> {
        Some(design::network_called(&self.session_chain)).filter(|label| !label.is_empty())
    }

    pub(crate) fn tip(&self) -> u64 {
        let status = self.status.ready().map_or(0, |status| status.height);
        status.max(self.head.height)
    }

    /// Blocks left in the epoch, while the node counts epochs.
    pub(crate) fn epoch_left(&self) -> Option<u64> {
        let status = self
            .status
            .ready()
            .filter(|status| status.epoch_length > 0)?;
        let closes = (status.epoch + 1) * status.epoch_length - 1;
        Some(closes.saturating_sub(status.height))
    }

    pub(crate) fn kind_of(&self, account: &Account) -> String {
        let names = self.accounts.names();
        view::design::kind(&account.kind(), |manager| names.called_or_number(manager))
    }

    pub(crate) fn holder(&self, key: &[u8]) -> Holder {
        match self.accounts.names().holder(key) {
            Holder::Coming if self.accounts.refused().is_some() => Holder::Nobody,
            holder => holder,
        }
    }

    pub(crate) fn signer_name(&self, key: &[u8]) -> String {
        let name = match self.holder(key) {
            Holder::Account(number) => self.name_of(number),
            Holder::Coming => String::new(),
            Holder::Nobody => short(key),
        };
        match name.is_empty() & self.accounts.refused().is_some() {
            true => short(key),
            false => name,
        }
    }

    /// Whether the programs role runs `program`.
    pub(crate) fn runs(&self, program: &str) -> Option<&programs_contract::Entry> {
        self.network
            .ready()?
            .programs
            .iter()
            .find(|entry| entry.program == program)
    }

    pub(crate) fn source_of(&self, name: &str) -> Option<&programs_contract::Provenance> {
        let mut built = self.built.ready()?.iter();
        let built = built.find(|built| built.program == name)?;
        Some(&built.source)
    }

    pub(crate) fn reads_source(&self, name: &str) -> bool {
        let is_settled = self.built.ready().is_some() | self.built.failed().is_some();
        self.runs(name).is_some() & !is_settled
    }

    /// Whether the programs role lists `name` as a view with no program.
    pub(crate) fn lists(&self, name: &str) -> Option<&programs_contract::View> {
        self.network
            .ready()?
            .views
            .iter()
            .find(|view| view.name == name)
    }

    /// The code behind `name`: the program's, or the view-only entry's.
    pub(crate) fn code_of(&self, name: &str) -> Option<abi::BlobId> {
        self.runs(name)
            .map(|entry| entry.code)
            .or_else(|| self.lists(name).map(|view| view.view))
    }
}
