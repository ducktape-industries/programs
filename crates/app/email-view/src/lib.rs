//! Email: mail at the network's own addresses, read and answered by the people of each. What comes
//! and what goes is opened and sealed on this device alone (email-sealed), with the key it keeps of
//! each address (`keys.rs`), which reaches it through the address's sealed conversation (`member.rs`).

#[macro_use(say)]
extern crate view as _;

mod address;
mod body;
mod draft;
mod inbox;
mod keys;
mod member;
mod opens;
mod people;
mod proof;
mod read;
mod route;
mod send;
mod talk;
#[cfg(test)]
mod tests;
mod ui;
mod words;
mod writing;

use std::collections::BTreeMap;

use abi::open::Later;
use conversations_sealed::Entering;
use email_contract::{Letter, MailId, Mailbox, MailboxId, Name, Op, Person, ThreadId};
use email_sealed::Opens;
use mls_view::ready;
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found, Principal};
use view::methods::{
    ChainHeads, FileSaveBytes, HostRoute, HostVisible, Hosted, KeyState, SaveBytes, WatchKey,
    refusal,
};
use view::nobody::Nobody;
use view::prelude::*;

use address::{Asking, Deciding};
use draft::Draft;
use inbox::Inbox;
use keys::Keeper;
use member::{InApp, Mailboxes, Slot};
use people::Picking;
use proof::Proof;
use read::Addresses;
use route::Route;
use send::{Leaving, Went};
use talk::Talk;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Reader {
    chain: String,
    signer: Vec<u8>,
    account: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Email {
    route: Route,
    /// Whether the list is the archive, which a thread or a letter opened from it keeps beside it.
    lists_archive: bool,
    /// The address whose list stays beside a page that is of none.
    beside: Option<MailboxId>,
    /// What is written and not sent, by the route it is written at.
    drafts: BTreeMap<String, Draft>,
    address: TextField,
    reader: Option<Reader>,
    whose: view::Whose,
    #[serde(skip)]
    key: Option<KeyState>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    is_visible: bool,
    /// Whether this app draws code with lines of its own as one box.
    #[serde(skip)]
    boxes_code: bool,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    addresses: Reread<Addresses>,
    /// The address the route names where it is one that appeared under an ending.
    #[serde(skip)]
    named: Reread<Option<Mailbox>>,
    #[serde(skip)]
    domains: Reread<Vec<String>>,
    #[serde(skip)]
    slot: Slot,
    #[serde(skip)]
    entering: Entering,
    #[serde(skip)]
    keeping: Option<Task<()>>,
    #[serde(skip)]
    keepers: BTreeMap<MailboxId, Entity<Keeper>>,
    #[serde(skip)]
    lending: Option<Task<()>>,
    #[serde(skip)]
    inbox: Option<Entity<Inbox>>,
    #[serde(skip)]
    talk: Option<Entity<Talk>>,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    people: Found,
    #[serde(skip)]
    picking: Option<Picking>,
    /// What ownership keeps of the address whose details are open.
    #[serde(skip)]
    deciding: Option<Entity<Deciding>>,
    #[serde(skip)]
    asking: Option<Asking>,
    #[serde(skip)]
    copied: design::Answers,
    /// The mail whose "Encryption details" are open.
    #[serde(skip)]
    proof: Option<Proof>,
    /// The op sent for a press, until it is told how it went.
    #[serde(skip)]
    out: Option<Task<()>>,
    #[serde(skip)]
    refused: Option<String>,
}

impl View for Email {
    const NAME: &'static str = crate::sentences::email.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/mail.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        // the time mails are told by
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        // the parts of a mail's sealed body
        Capability::Blob,
        // a mail's text copied whole on a phone, and what is pasted in a letter
        Capability::Clipboard,
        // files put with a letter, and those that came with a mail saved
        Capability::File,
        // this device's member of each address's sealed conversation
        Capability::Key,
        Capability::Store,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);
    const SHORTCUTS: &'static [view::Shortcut] = writing::SHORTCUTS;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.go(Route::of(&route), cx)
            }
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refused) => cx.log_refused("this device's key", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(visible) => view.is_shown(visible, cx),
            Err(refused) => cx.log_refused("visibility", &refused),
        })
        .detach();
        cx.observe_self(|view, _, cx| view.look_for_whom(cx))
            .detach();
        let hosted = cx.host().hosted();
        cx.hear(hosted, |view, hosted, cx| {
            view.boxes_code = hosted.as_ref().is_some_and(Hosted::draws_code_blocks);
            cx.notify();
        })
        .detach();
        self.read(cx);
    }
}

export_view!(Email);

impl Email {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        let reader = Reader {
            chain: session.chain_id,
            signer: design::unhex(&session.signer).unwrap_or_default(),
            account: session.account,
        };
        if self.reader.as_ref() == Some(&reader) {
            return;
        }
        if somebody_else {
            *self = Self {
                route: std::mem::take(&mut self.route),
                visits: std::mem::take(&mut self.visits),
                accounts: std::mem::take(&mut self.accounts),
                people: Found::who_answer(),
                whose: std::mem::take(&mut self.whose),
                key: self.key.take(),
                is_visible: self.is_visible,
                boxes_code: self.boxes_code,
                ..Self::default()
            };
        }
        self.reader = Some(reader);
        self.read(cx);
        cx.notify();
    }

    fn account(&self) -> Option<u64> {
        self.reader.as_ref()?.account
    }

    fn nobody(&self) -> Option<Nobody> {
        let reader = self.reader.as_ref()?;
        Nobody::of(&reader.chain, reader.account, self.key.as_ref())
    }

    /// Reads everything from the start, for whoever is seated now.
    fn read(&mut self, cx: &mut Context<Self>) {
        self.keepers.clear();
        self.keeping = None;
        self.entering = Entering::Unread;
        (self.inbox, self.talk) = (None, None);
        self.addresses = Reread::default();
        self.named = Reread::default();
        self.read_addresses(cx);
        self.open_page(cx);
    }

    fn read_addresses(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.addresses,
            |_, reading| read::addresses(reading.host(), me),
            Self::read_addresses,
            Self::addresses_read,
        );
    }

    fn read_domains(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.domains,
            |_, reading| read::domains(reading.host()),
            Self::read_domains,
        );
    }

    fn addresses_read(&mut self, cx: &mut Context<Self>) {
        let read: Vec<MailboxId> = self.mine().map(|mailbox| mailbox.id).collect();
        self.keep_keys(&read, cx);
        self.read_named(cx);
        self.open_places(cx);
        cx.notify();
    }

    /// Reads the address the route names where no list holds it.
    fn read_named(&mut self, cx: &mut Context<Self>) {
        let is_listed = |id: &MailboxId| self.mailboxes().iter().any(|it| it.id == *id);
        let unlisted = self.route.mailbox().filter(|id| !is_listed(id));
        let Some(mailbox) = unlisted.filter(|_| self.addresses.ready().is_some()) else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.named,
            move |_, reading| read::named(reading.host(), mailbox),
            Self::read_named,
            |view, cx| {
                view.open_places(cx);
                view.name_place(cx);
                cx.notify();
            },
        );
    }

    /// Whether the address the route names is still read, and nothing says yet that it is none.
    fn is_finding(&self) -> bool {
        self.at().is_none() && self.named.is_loading()
    }

    fn open_name(&mut self, name: &Name, cx: &mut Context<Self>) {
        let Some(ending) = self.at().cloned() else {
            return;
        };
        let named = Mailbox {
            id: name.mailbox,
            address: name.address.clone(),
            opened: name.opened,
            within: Later(Some(ending.id)),
            ..ending
        };
        self.named = Loadable::Ready(Some(named)).into();
        self.go(Route::Inbox(name.mailbox), cx);
    }

    fn mailboxes(&self) -> &[Mailbox] {
        let addresses = self.addresses.ready();
        addresses.map_or(&[], |addresses| &addresses.mailboxes)
    }

    fn owns(&self) -> bool {
        self.addresses
            .ready()
            .is_some_and(|addresses| addresses.owns)
    }

    fn reads(&self, mailbox: &Mailbox) -> bool {
        let me = self.account();
        me.is_some_and(|me| mailbox.readers.contains(&me))
    }

    /// The addresses this account reads.
    fn mine(&self) -> impl Iterator<Item = &Mailbox> {
        let mailboxes = self.mailboxes().iter();
        mailboxes.filter(|mailbox| self.reads(mailbox))
    }

    fn mailbox(&self, id: MailboxId) -> Option<&Mailbox> {
        let named = self.named.ready().into_iter().flatten();
        let mut all = self.mailboxes().iter().chain(named);
        all.find(|mailbox| mailbox.id == id)
    }

    fn home_of(&self, mailbox: MailboxId) -> MailboxId {
        self.mailbox(mailbox).map_or(mailbox, Mailbox::home)
    }

    /// Whether the address the route is at appeared under an ending, whose list stands under its own.
    fn is_under_an_ending(&self) -> bool {
        self.at().is_some_and(|at| at.home() != at.id)
    }

    /// The address the route is at: the one it names, else one this account reads, the one it came
    /// from or the first.
    fn at(&self) -> Option<&Mailbox> {
        if let Some(named) = self.route.mailbox() {
            return self.mailbox(named);
        }
        let beside = self.beside.filter(|_| self.route != Route::First);
        let mut mine = self.mine();
        let came_from = beside.and_then(|beside| self.mine().find(|it| it.id == beside));
        came_from.or_else(|| mine.next())
    }

    /// The address whose details are open.
    fn detailed(&self) -> Option<&Mailbox> {
        match self.route {
            Route::People(mailbox) | Route::ManageOne(mailbox) => self.mailbox(mailbox),
            _ => None,
        }
    }

    fn keep_keys(&mut self, read: &[MailboxId], cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        self.keepers.retain(|mailbox, _| read.contains(mailbox));
        for mailbox in read {
            if self.keepers.contains_key(mailbox) {
                continue;
            }
            let (mailbox, slot) = (*mailbox, self.slot.clone());
            let keeper = cx.new(|cx| Keeper::of(mailbox, me, slot, cx));
            cx.observe(&keeper, move |view, _, cx| view.key_moved(mailbox, cx))
                .detach();
            self.keepers.insert(mailbox, keeper);
        }
        let enters = !self.keepers.is_empty() && self.keeping.is_none();
        if enters {
            self.follow_account(cx);
        }
        self.lend_keys(cx);
    }

    /// Lends this device the key each address its person reads takes mail under, once all of them were read.
    /// What it was lent before of any other address is taken back with that.
    fn lend_keys(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        let mut standing = Vec::new();
        for (mailbox, keeper) in &self.keepers {
            let keeper = keeper.get();
            let read = keeper.stands.as_ref();
            let Some(stands) = read.filter(|_| !self.key_is_coming(*mailbox)) else {
                return;
            };
            standing.extend(stands.key().map(|key| (*mailbox, key)));
        }
        let (host, slot) = (cx.host(), self.slot.clone());
        let lending = async move { email_sealed::lend(&host, &slot, me, standing).await };
        self.lending = Some(cx.land(lending, |_, lent, cx| {
            if let Err(refusal) = lent {
                cx.host()
                    .log(format!("the addresses' keys were not lent: {refusal}"));
            }
        }));
    }

    /// Keeps this device in its account's group, through which the address's key reaches it.
    fn follow_account(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        let slot = self.slot.clone();
        self.keeping = Some(cx.keep(
            move |_, reading| {
                let (host, slot) = (reading.host(), slot.clone());
                async move {
                    let held = ready(&host, &slot, me).await?;
                    conversations_sealed::kept_by::<Mailboxes>(&host, &held).await
                }
            },
            move |view, by, cx| match by {
                Ok(_) => view.enter(false, cx),
                Err(refusal) => view.entered(me, Err(refusal), true, cx),
            },
        ));
    }

    fn enter(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        let Some(Reader {
            signer,
            account: Some(me),
            ..
        }) = self.reader.clone()
        else {
            return;
        };
        let (host, slot) = (cx.host(), self.slot.clone());
        let entering =
            async move { email_sealed::enter::<InApp>(&host, &slot, me, &signer, by_hand).await };
        cx.land(entering, move |view, kept, cx| {
            view.entered(me, kept, by_hand, cx)
        })
        .detach();
    }

    /// A device that waits is let in by the press that opened Email, once.
    fn entered(
        &mut self,
        me: u64,
        kept: Result<bool, Error>,
        by_hand: bool,
        cx: &mut Context<Self>,
    ) {
        if self.account() != Some(me) {
            return;
        }
        if let Err(refusal) = &kept {
            cx.log_refused("this device's place in its account", refusal);
        }
        let entering = Entering::of(&kept);
        let may_press = entering == Entering::Waiting && !by_hand;
        if may_press {
            return self.enter(true, cx);
        }
        if self.entering == entering {
            return;
        }
        self.entering = entering;
        let keepers: Vec<Entity<Keeper>> = self.keepers.values().cloned().collect();
        for keeper in keepers {
            keeper.update(cx, |keeper, cx| keeper.follow(cx));
        }
        cx.notify();
    }

    /// Whether this device's key of an address is still read, and nothing says yet what opens here.
    fn key_is_coming(&self, mailbox: MailboxId) -> bool {
        let Some(keeper) = self.keepers.get(&self.home_of(mailbox)) else {
            return false;
        };
        let keeper = keeper.get();
        match &keeper.stands {
            None => keeper.unread.is_none(),
            Some(stands) => !stands.opens && self.entering == Entering::Unread,
        }
    }

    fn opens(&self, mailbox: MailboxId) -> Option<Opens> {
        let chain = &self.reader.as_ref()?.chain;
        let mailbox = self.mailbox(mailbox)?;
        let keeper = self.keepers.get(&mailbox.home())?.get();
        let secrets = keeper.stands.as_ref()?.secrets.clone();
        Some(Opens::of(chain, &mailbox.address, secrets))
    }

    fn key_moved(&mut self, home: MailboxId, cx: &mut Context<Self>) {
        if let Some(inbox) = self.inbox.clone() {
            let at = inbox.get().mailbox;
            if self.home_of(at) == home {
                let opens = self.opens(at);
                inbox.update(cx, |inbox, cx| inbox.opens_with(opens, cx));
            }
        }
        if let Some(talk) = self.talk.clone() {
            let at = talk.get().mailbox;
            if self.home_of(at) == home {
                let opens = self.opens(at);
                talk.update(cx, |talk, cx| talk.opens_with(opens, cx));
            }
        }
        self.lend_keys(cx);
        cx.notify();
    }

    /// Holds what the page of the route is drawn from, whoever is seated and however it came up.
    fn open_page(&mut self, cx: &mut Context<Self>) {
        self.lists_archive = match self.route {
            Route::Archive(_) => true,
            Route::Thread(..) | Route::Write(..) => self.lists_archive,
            Route::First | Route::Inbox(_) | Route::People(_) => false,
            Route::AddAddress | Route::Manage | Route::ManageOne(_) => false,
        };
        if self.route.writes() {
            self.drafts.entry(self.route.path()).or_default();
        }
        if self.route == Route::AddAddress {
            self.read_domains(cx);
        }
        self.read_named(cx);
        self.open_places(cx);
    }

    /// Opens the details, the list and the thread the route is at, and leaves those it is not.
    fn open_places(&mut self, cx: &mut Context<Self>) {
        self.open_details(cx);
        let at = self.at().filter(|mailbox| self.reads(mailbox)).cloned();
        let (Some(me), Some(at)) = (self.account(), at) else {
            (self.inbox, self.talk) = (None, None);
            return;
        };
        let mailbox = at.id;
        let archived = self.lists_archive;
        let listed = self.inbox.as_ref().is_some_and(|inbox| {
            let inbox = inbox.get();
            (inbox.mailbox, inbox.archived) == (mailbox, archived)
        });
        if !listed {
            let opens = self.opens(mailbox);
            self.stand = design::Stand::default();
            self.inbox = Some(cx.new(|cx| Inbox::of(&at, archived, me, opens, cx)));
        }
        let Some(thread) = self.route.thread() else {
            self.talk = None;
            return;
        };
        let is_open = self
            .talk
            .as_ref()
            .is_some_and(|talk| talk.get().thread == thread);
        if !is_open {
            let (opens, is_visible) = (self.opens(mailbox), self.is_visible);
            let place = (mailbox, thread);
            let talk = cx.new(|cx| Talk::of(place, me, opens, is_visible, cx));
            self.talk = Some(talk);
        }
    }

    fn is_shown(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.is_visible = visible;
        if let Some(talk) = self.talk.clone() {
            talk.update(cx, |talk, cx| talk.is_shown(visible, cx));
        }
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.refused = None;
        self.lists_archive &= route.mailbox() == self.route.mailbox();
        if route != self.route {
            (self.picking, self.asking) = (None, None);
            self.proof = None;
            self.beside = self.at().map(Mailbox::home);
            let named = self.named.ready().into_iter().flatten().next();
            let is_at_it = named.is_some_and(|named| route.mailbox() == Some(named.id));
            if !is_at_it {
                self.named = Reread::default();
            }
            self.route = route;
            self.drafts.retain(|_, draft| !draft.is_untouched());
        }
        self.open_page(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn select(&mut self, thread: ThreadId, cx: &mut Context<Self>) {
        let Some(mailbox) = self.at().map(|mailbox| mailbox.id) else {
            return;
        };
        self.stand = self.stand.goes_to(ui::row_id(thread), self.stand.at());
        self.go(Route::Thread(mailbox, thread), cx);
    }

    /// How many pages the route stands over the inbox of a listed address.
    fn depth(&self) -> usize {
        let over = match self.route {
            Route::First | Route::Inbox(_) => 0,
            Route::Manage | Route::Archive(_) | Route::People(_) => 1,
            Route::ManageOne(_) | Route::AddAddress => 2,
            Route::Thread(..) | Route::Write(..) => 1 + usize::from(self.lists_archive),
        };
        over + usize::from(self.is_under_an_ending())
    }

    /// The page under the one the route is at.
    fn under(&self) -> Route {
        match (&self.route, self.route.mailbox()) {
            (Route::ManageOne(_) | Route::AddAddress, _) => Route::Manage,
            (Route::Manage, _) => (self.at()).map_or(Route::First, |at| Route::Inbox(at.id)),
            (Route::Thread(..) | Route::Write(..), Some(mailbox)) if self.lists_archive => {
                Route::Archive(mailbox)
            }
            (Route::Inbox(_), Some(mailbox)) => Route::Inbox(self.home_of(mailbox)),
            (_, Some(mailbox)) => Route::Inbox(mailbox),
            (_, None) => Route::First,
        }
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).map_or(Route::First, Route::of);
        self.go(route, cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (self.depth(), self.route.path().into_bytes())
    }

    fn step_back(&mut self, cx: &mut Context<Self>) {
        if self.proven().is_some() {
            return self.close_proof(cx);
        }
        if self.asking.is_some() {
            return self.asks(None, cx);
        }
        match self.visits.pops(self.depth()) {
            true => self.go(self.under(), cx),
            false => self.visits.back(cx),
        }
    }

    fn show_list(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(self.under(), cx);
    }

    /// Leaves the page for the one under it, wherever the reader came from.
    fn leave_page(&mut self, cx: &mut Context<Self>) {
        self.go(self.under(), cx);
    }

    fn link_to(&self, thread: ThreadId) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let mailbox = self.at()?.id.to_string();
        let thread = thread.to_string();
        ducklink::mint(chain, email_contract::PROGRAM, &[&mailbox, &thread])
    }

    fn named(&self, account: u64) -> String {
        let names = self.accounts.names();
        words::account(account, names.name(&Principal::Account(account)))
    }

    /// The name a letter's writer goes by in a list, the reader's own as "You".
    fn called(&self, account: u64) -> String {
        match self.account() == Some(account) {
            true => say!(you).to_owned(),
            false => self.named(account),
        }
    }

    /// An account's name in a list of people, the reader's own said to be theirs.
    fn named_here(&self, account: u64) -> String {
        let named = self.named(account);
        match self.account() == Some(account) {
            true => words::your_own(&named),
            false => named,
        }
    }

    fn dismiss_refused(&mut self, cx: &mut Context<Self>) {
        self.refused = None;
        cx.notify();
    }

    /// Runs one press's work at a time, `done` with what it answered.
    fn act(
        &mut self,
        work: impl Future<Output = Result<Vec<u8>, String>> + 'static,
        done: impl FnOnce(&mut Self, Vec<u8>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.out.is_some() {
            return;
        }
        self.refused = None;
        self.out = Some(cx.hear(work, move |view, ended, cx| {
            view.out = None;
            match ended {
                Ok(answered) => done(view, answered, cx),
                Err(said) => view.refused = Some(said),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn archive(&mut self, thread: ThreadId, archived: bool, cx: &mut Context<Self>) {
        let op = Op::Archive { thread, archived };
        let sent = send::pressed(cx.host(), op);
        self.act(sent, move |view, _, cx| view.leave_thread(thread, cx), cx);
    }

    fn delete(&mut self, thread: ThreadId, cx: &mut Context<Self>) {
        let sent = send::pressed(cx.host(), Op::Delete { thread });
        self.act(sent, move |view, _, cx| view.leave_thread(thread, cx), cx);
    }

    fn leave_thread(&mut self, thread: ThreadId, cx: &mut Context<Self>) {
        if self.route.thread() == Some(thread) {
            self.leave_page(cx);
        }
    }

    fn set_readers(&mut self, mailbox: MailboxId, readers: Vec<u64>, cx: &mut Context<Self>) {
        let op = Op::SetReaders { mailbox, readers };
        let sent = send::pressed(cx.host(), op);
        self.act(sent, |view, _, _| view.asking = None, cx);
    }

    fn add_address(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        let written = self.address.text();
        let Some(address) = email_contract::address(&written) else {
            self.refused = Some(words::no_address(written.trim()));
            return cx.notify();
        };
        let readers = vec![me];
        let sent = send::pressed(cx.host(), Op::Open { address, readers });
        self.act(
            sent,
            |view, opened, cx| {
                view.address.reset("");
                if let Ok(mailbox) = abi::decode::<MailboxId>(&opened) {
                    view.visits.replaces();
                    view.go(Route::People(mailbox), cx);
                }
            },
            cx,
        );
    }

    /// The letter as the route has it written, with the thread it goes in.
    fn written(&self, draft: &Draft, from: &str) -> Result<(Option<ThreadId>, Letter), String> {
        let letter = match (&self.talk, self.route.thread()) {
            (Some(talk), Some(_)) => talk.get().answer(from, draft),
            _ => draft.letter(from),
        }?;
        match email_sealed::says_nothing(&letter.text, &letter.files) {
            true => Err(say!(write_something_first).to_owned()),
            false => Ok((self.route.thread().or(draft.thread), letter)),
        }
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let path = self.route.path();
        let Some(mailbox) = self.at().cloned() else {
            return;
        };
        let (Some(draft), Some(opens)) = (self.drafts.get(&path), self.opens(mailbox.id)) else {
            return;
        };
        let waits = draft.is_busy() || draft.is_over_by().is_some();
        if waits {
            return;
        }
        let written = self.written(draft, &mailbox.address);
        let written = written.map(|(thread, letter)| {
            let in_doubt = draft.in_doubt(&letter);
            (thread, letter, in_doubt)
        });
        let Some(draft) = self.drafts.get_mut(&path) else {
            return;
        };
        draft.refused = None;
        match written {
            Err(said) => draft.refused = Some(said),
            Ok((thread, letter, in_doubt)) => {
                let leaving = Leaving {
                    mailbox,
                    opens,
                    thread,
                    letter: letter.clone(),
                };
                let sent = send::letter(cx.host(), leaving, in_doubt);
                draft.out = Some(cx.hear(sent, move |view, went, cx| {
                    view.went(path, (thread, letter), went, cx);
                    cx.notify();
                }));
            }
        }
        cx.notify();
    }

    fn went(
        &mut self,
        path: String,
        (thread, letter): (Option<ThreadId>, Letter),
        went: Went,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.drafts.get_mut(&path) else {
            return;
        };
        draft.out = None;
        match went {
            Went::Refused(said) => draft.refused = Some(said),
            Went::InDoubt(op, said) => {
                draft.in_doubt = Some((letter, op));
                draft.refused = Some(said);
            }
            Went::Kept(mail) => {
                self.drafts.insert(path.clone(), Draft::default());
                let is_open = self.route.path() == path;
                let written_at = Route::of(&path);
                if let (true, Route::Write(mailbox, _)) = (is_open, written_at) {
                    self.visits.replaces();
                    self.go(Route::Thread(mailbox, thread.unwrap_or(mail)), cx);
                }
            }
        }
    }

    fn send_again(&mut self, mail: MailId, cx: &mut Context<Self>) {
        let Some(talk) = &self.talk else {
            return;
        };
        let talk = talk.get();
        let held = talk.thread();
        let mut mails = held.iter().flat_map(|held| &held.mails);
        let mail = mails.find(|kept| kept.id == mail).cloned();
        let (Some(mail), Some(opens)) = (mail, self.opens(talk.mailbox)) else {
            return;
        };
        drop(talk);
        let sent = send::again(cx.host(), opens, mail);
        self.act(sent, |_, _, _| {}, cx);
    }

    /// Opens a new letter filled with one that did not go out.
    fn write_over(&mut self, mail: MailId, cx: &mut Context<Self>) {
        let Some(talk) = &self.talk else {
            return;
        };
        let talk = talk.get();
        let Some(opened) = talk.opened(mail) else {
            return;
        };
        let route = Route::Write(talk.mailbox, Some(mail));
        let draft = Draft::over(&opened.read, talk.thread);
        drop(talk);
        self.drafts.entry(route.path()).or_insert(draft);
        self.go(route, cx);
    }

    /// Has the answer being written go to these others on the mail too, or to who wrote it alone.
    fn turn_others(&mut self, others: &[Person], cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get_mut(&self.route.path()) {
            draft.turn(others);
        }
        cx.notify();
    }

    fn copy_text(&mut self, mail: MailId, cx: &mut Context<Self>) {
        let talk = self.talk.as_ref().map(Entity::get);
        let opened = talk.as_ref().and_then(|talk| talk.opened(mail));
        let Some(text) = opened.map(|opened| opened.read.text.clone()) else {
            return;
        };
        drop(talk);
        design::copies(text, ui::copy_id(mail), |view| &mut view.copied, cx);
    }

    fn save(&mut self, mail: MailId, file: usize, cx: &mut Context<Self>) {
        let Some(talk) = &self.talk else {
            return;
        };
        let talk = talk.get();
        let opened = talk.opened(mail);
        let Some(file) = opened.and_then(|opened| opened.read.carried().nth(file)) else {
            return;
        };
        let saved = cx.host().ask::<FileSaveBytes>(SaveBytes {
            name: file.name.clone(),
            bytes: file.bytes.clone(),
        });
        drop(talk);
        let saved = async move {
            match saved.await {
                Ok(_) => Ok(Vec::new()),
                Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {
                    Err(say!(this_app_cant_save_sealed).to_owned())
                }
                Err(refused) => Err(design::sentence(&refused)),
            }
        };
        self.act(saved, |_, _, _| {}, cx);
    }
}

impl Render for Email {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.letter_is_drawn();
        ui::render(self, window, cx)
    }
}

view::sentences!();
