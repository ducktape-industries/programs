//! The state Explorer keeps: where it is, and what it read. Rows are the
//! programs' own types, worded only when drawn (`ui/`).
use std::ops::Range;

use identity_contract::Account;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::{Accounts, Counts, Found, Holder, Principal};
use view::borsh_bytes;
use view::design::Pages;
use view::faces::Wearer;
use view::methods::CarriedView;
use view::prelude::*;
use view::wire::manifest::Manifest;

use crate::acting::Acting;
use crate::chain::{BlockRow, Chain, Shown, TxRow};

/// Where the explorer is: a list under a tab, or one thing opened from it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    #[default]
    Overview,
    Blocks,
    Block(u64),
    Transactions(Option<String>),
    Tx {
        height: u64,
        position: u32,
    },
    Accounts,
    Account(u64),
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
            Route::Tx { height, position } => format!("tx/{height}/{position}"),
            Route::Accounts => "accounts".into(),
            Route::Account(number) => format!("account/{number}"),
            Route::Programs => "programs".into(),
            Route::Program(name) => format!("program/{name}"),
        }
    }

    /// The page a link's tail names, if it names one.
    pub fn from_path(path: &str) -> Option<Route> {
        let parts: Vec<&str> = path.split('/').collect();
        Some(match parts.as_slice() {
            [""] => Route::Overview,
            ["blocks"] => Route::Blocks,
            ["block", height] => Route::Block(ducklink::number(height)?),
            ["txs"] => Route::Transactions(None),
            ["txs", program] if !program.is_empty() => Route::Transactions(Some((*program).into())),
            ["tx", height, position] => Route::Tx {
                height: ducklink::number(height)?,
                position: ducklink::number(position)?.try_into().ok()?,
            },
            ["accounts"] => Route::Accounts,
            ["account", number] => Route::Account(ducklink::number(number)?),
            ["programs"] => Route::Programs,
            ["program", name] if !name.is_empty() => Route::Program((*name).into()),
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
            Route::Accounts | Route::Account(_) => 3,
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

pub(crate) fn acted_listing(
    view: &mut Explorer,
) -> Option<&mut Paged<activity_contract::Frame, Explorer>> {
    view.acted.as_mut().map(|(_, frames)| frames)
}

/// A listing once its first page has landed; until then its refusal, or
/// `None` while it is on its way.
pub(crate) fn landed<T>(
    listing: Option<&Paged<T, Explorer>>,
) -> Result<&Paged<T, Explorer>, Option<Error>> {
    let listing = listing.ok_or(None)?;
    if let Some(refusal) = listing.failed().cloned() {
        return Err(Some(refusal));
    }
    if listing.is_loading() {
        return Err(None);
    }
    Ok(listing)
}

/// One account as identity holds it: its number and, if there is one, all of it.
#[derive(Clone, PartialEq)]
pub struct Whole {
    pub(crate) number: u64,
    pub(crate) account: Option<Account>,
}

/// How many transactions activity counts for each of some accounts.
#[derive(Clone, PartialEq)]
pub struct Used {
    pub(crate) of: Vec<u64>,
    pub(crate) list: Vec<activity_contract::Used>,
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
    // what each running program's code says it was built from
    #[serde(default, with = "borsh_bytes")]
    pub sources: Vec<programs_contract::Built>,
}

impl Note {
    /// What a write came to: on the Programs page it sits in the page's
    /// own scroll (Expo `Outcomes`, `programs.tsx:150`).
    pub(crate) fn of_a_write(&self) -> bool {
        matches!(self, Note::Sent(_) | Note::Refused(_))
    }

    pub(crate) fn said_in_place(&self) -> bool {
        matches!(self, Note::Copied(_))
    }
}

/// The page a link named by a hash (`block/<hash>`, `tx/<hash>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Linked {
    Block,
    Tx,
}

/// The line under the bar: what a search, a link or a copy came to. Worded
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
    /// what was copied: "the link", "the code id"
    Copied(String),
    /// an op the node took, in words
    Sent(String),
    /// a read refused (`design::sentence`), or a write that did not land
    /// (`design::failure`)
    Refused(String),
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
    /// the search field, as typed
    pub(crate) search: TextField,
    pub(crate) note: Option<Note>,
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
    #[serde(skip)]
    pub(crate) entered: Option<String>,
    #[serde(skip)]
    pub(crate) listed: Option<Paged<Account, Explorer>>,
    #[serde(skip)]
    pub(crate) reached: Range<usize>,
    #[serde(skip)]
    pub(crate) whole: Reread<Whole>,
    pub(crate) validators: Reread<Vec<Vec<u8>>>,
    pub(crate) network: Reread<Network>,
    #[serde(skip)]
    pub(crate) used: Reread<Used>,
    /// what the account page on screen did, newest first, a page at a
    /// time (`read_acted`), and whose it is
    #[serde(skip)]
    pub(crate) acted: Option<(u64, Paged<activity_contract::Frame, Explorer>)>,
    #[serde(skip)]
    pub(crate) days: crate::days::Days,
    /// a block opened outside the window
    #[serde(skip)]
    pub(crate) opened: Loadable<Option<BlockRow>>,
    /// what the code of the program page on screen declares (`blob.manifest`),
    /// and the id of the code it was asked of; read again when the page
    /// names other code (`read_manifest`)
    #[serde(skip)]
    pub(crate) manifest: Loadable<Option<Manifested>>,
    #[serde(skip)]
    pub(crate) manifest_of: Option<String>,
    #[serde(skip)]
    pub(crate) ranged: crate::load::Ranged,
    pub(crate) located: Loadable<Option<TxRow>>,
    /// a phone's Activity rows: the transactions behind the account page's
    /// newest frames, read by their place (`read_rows`)
    #[serde(skip)]
    pub(crate) acted_rows: Loadable<Vec<TxRow>>,
    /// the account and the places of the frames `acted_rows` was read for
    #[serde(skip)]
    pub(crate) rows_of: Option<(u64, Vec<(u64, u32)>)>,
    #[serde(skip)]
    pub(crate) shown: Shown,
    #[serde(skip)]
    pub(crate) pulling: bool,
    /// the newest height `chain.heads` announced; the status moves to it
    /// when the page that reaches it lands (`pull`), not before
    #[serde(skip)]
    pub(crate) head: u64,
    /// the status read again while the one on screen stays
    #[serde(skip)]
    pub(crate) rereading_status: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) rem: f32,
    /// the device's pointer is a finger, read from the window each render:
    /// the phone's pages stack under Back, the desktop's do not
    #[serde(skip)]
    pub(crate) touch: bool,
    /// the list the arrows are in, and the row they are on
    #[serde(skip)]
    pub(crate) cursor: Option<(&'static str, usize)>,
    /// the scroll of the list drawn as a window (`ui::Rows::shown`): one
    /// list at a time, as `cursor`; a page opens at its top (`go`)
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) suggested: UniformListScrollHandle,
    /// the page each tab showed last, which an arrow onto the tab opens
    /// again (→ then ← comes back to the block it left); `None`, the tab's
    /// own list. Kept with `route`, so a restored view comes back the same.
    pub(crate) left: [Option<Route>; 5],
    /// who reads and what they change, read again on every open
    #[serde(skip)]
    pub(crate) acting: Acting,
    /// the phone's root title row is the search field (the Expo header's
    /// search), not the title
    #[serde(skip)]
    pub(crate) searching: bool,
    /// the phone's sheet over the page, if one is open
    #[serde(skip)]
    pub(crate) sheet: Option<Sheet>,
    #[serde(skip)]
    pub(crate) sending: Option<crate::sending::Sending>,
    #[serde(skip)]
    pub(crate) schemas: crate::sending::Schemas,
    #[serde(skip)]
    pub(crate) sends: u64,
    #[serde(skip)]
    pub(crate) chat: view::Running,
}

/// A sheet the phone opens over the Programs page (Expo `programs.tsx`);
/// a form is [`Acting::form`], as on the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    Add,
    /// one program's or view-only entry's sheet: its page, its
    /// transactions, the reader's presses on it
    Program(String),
}

/// What the code behind a program page declares, as far as it has been
/// read (`blob.manifest`).
pub(crate) enum Declared<'a> {
    Reading,
    /// the node refused the read
    Refused(&'a Error),
    /// no capability to list, and why
    Nothing(Unlisted),
    /// what its view asks of the host
    Asks(&'a Manifest),
}

/// Why a program page lists no capability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unlisted {
    /// the node does not hold the code
    NoCode,
    /// a program whose code carries no view
    NoView,
    /// a view-only entry whose blob carries no view
    NoListedView,
    /// a view whose manifest this app cannot read
    Unreadable,
    /// a view that asks for nothing
    AsksNothing,
}

impl Unlisted {
    pub(crate) fn sentence(self) -> &'static str {
        match self {
            Unlisted::NoCode => "The node does not hold this code yet.",
            Unlisted::NoView => {
                "This program draws nothing: no view, so nothing is asked of the host."
            }
            Unlisted::NoListedView => "This app cannot read this view's manifest.",
            Unlisted::Unreadable => {
                "Its view carries a manifest this app cannot read: built for another wire, or asking a capability this app does not have."
            }
            Unlisted::AsksNothing => "Its view asks nothing of the host.",
        }
    }
}

impl Explorer {
    /// What the code of the program page on screen declares; `listed`, a
    /// view-only entry's.
    pub(crate) fn declared(&self, listed: bool) -> Declared<'_> {
        let blob = match &self.manifest {
            Loadable::Idle | Loadable::Loading(_) => return Declared::Reading,
            Loadable::Failed(refusal) => return Declared::Refused(refusal),
            Loadable::Ready(blob) | Loadable::Reloading(blob, _) => blob,
        };
        let manifest = match blob.as_ref().map(|blob| &blob.view) {
            None => return Declared::Nothing(Unlisted::NoCode),
            Some(None) if listed => return Declared::Nothing(Unlisted::NoListedView),
            Some(None) => return Declared::Nothing(Unlisted::NoView),
            Some(Some(CarriedView { manifest: None, .. })) => {
                return Declared::Nothing(Unlisted::Unreadable);
            }
            Some(Some(CarriedView {
                manifest: Some(manifest),
                ..
            })) => manifest,
        };
        if manifest.capabilities.is_empty() {
            Declared::Nothing(Unlisted::AsksNothing)
        } else {
            Declared::Asks(manifest)
        }
    }

    fn subject(&self) -> Option<u64> {
        match *self.pages.top() {
            Route::Account(number) => Some(number),
            Route::Tx { height, position } => self.holder(&self.tx_at(height, position)?.signer),
            _ => None,
        }
    }

    pub(crate) fn read_whole(&mut self, cx: &mut Context<Self>) {
        let Some(number) = self.subject() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.whole,
            identity_contract::ask::Get { number },
            move |account| Whole { number, account },
            |_, _| {},
        );
    }

    pub(crate) fn whole(&self, number: u64) -> Option<&Account> {
        let account = self.whole.ready()?.account.as_ref();
        account.filter(|account| account.number == number)
    }

    pub(crate) fn has_none(&self, number: u64) -> bool {
        let whole = self.whole.ready();
        whole.is_some_and(|whole| whole.number == number && whole.account.is_none())
    }

    pub(crate) fn listed(&self, index: usize) -> Option<&Account> {
        self.listed.as_ref()?.rows().get(index)
    }

    pub(crate) fn wearer(&self, account: &Account, cx: &mut Context<Explorer>) -> Wearer {
        self.accounts.faces().wearing(&account.face(), cx)
    }

    pub(crate) fn signer(&self, key: &[u8], cx: &mut Context<Explorer>) -> Wearer {
        let holder = self.holder(key);
        holder.map_or_else(Wearer::unknown, |number| {
            self.accounts.faces().of(number, cx)
        })
    }

    pub(crate) fn spoken(&self, number: u64) -> String {
        let account = Principal::Account(number);
        self.accounts.names().spoken(&account)
    }

    pub(crate) fn name_of(&self, number: u64) -> String {
        let account = Principal::Account(number);
        self.accounts.names().member(&account)
    }

    /// The network's label: the session's chain id before its salt
    /// (`<label>#<salt>`); none until a session names one.
    pub(crate) fn network_label(&self) -> Option<&str> {
        let chain = self.session_chain.as_str();
        let label = chain.split_once('#').map_or(chain, |(label, _)| label);
        (!label.is_empty()).then_some(label)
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
        view::design::kind(&account.kind(), |manager| {
            let manager = Principal::Account(manager);
            self.accounts.names().name(&manager).map(str::to_owned)
        })
    }

    pub(crate) fn holder(&self, key: &[u8]) -> Option<u64> {
        match self.accounts.names().holder(key) {
            Holder::Account(number) => Some(number),
            Holder::Coming | Holder::Nobody => None,
        }
    }

    pub(crate) fn used_by(&self, number: u64) -> Option<Vec<&activity_contract::Used>> {
        let used = self.used.ready()?;
        if !used.of.contains(&number) {
            return None;
        }
        let its = |used: &&activity_contract::Used| used.account == number;
        Some(used.list.iter().filter(its).collect())
    }

    /// The transactions activity recorded for account `number`, once read.
    pub(crate) fn sent_by(&self, number: u64) -> Option<u64> {
        let used = self.used_by(number)?;
        Some(used.iter().map(|used| used.frames).sum())
    }

    /// The programs account `number` used and how often, most first, then
    /// by name, once read.
    pub(crate) fn programs_used(&self, number: u64) -> Option<Vec<(&str, u64)>> {
        let mut used: Vec<(&str, u64)> = self
            .used_by(number)?
            .into_iter()
            .map(|used| (used.program.as_str(), used.frames))
            .collect();
        used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        Some(used)
    }

    /// What account `number` did, as far as it is read; `None` while no
    /// page of it is asked.
    pub(crate) fn acted(&self, number: u64) -> Option<&Paged<activity_contract::Frame, Explorer>> {
        let (account, acted) = self.acted.as_ref()?;
        (*account == number).then_some(acted)
    }

    /// When account `number` last signed with `key`, among the frames of it
    /// read: its newest page, or as far as its page was read on. A key
    /// last used further back reads as not used lately.
    pub(crate) fn last_signed(&self, number: u64, key: &[u8]) -> Option<u64> {
        let acted = self.acted(number)?;
        let frame = acted.rows().iter().find(|frame| frame.signer == key);
        frame.map(|frame| frame.time)
    }

    /// Whether the programs role runs `program`.
    pub(crate) fn runs(&self, program: &str) -> Option<&programs_contract::Entry> {
        self.network
            .ready()?
            .programs
            .iter()
            .find(|entry| entry.program == program)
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
