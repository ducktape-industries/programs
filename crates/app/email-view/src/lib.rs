//! Email: mail at the network's own addresses, read and answered by the people of each. What comes
//! and what goes is opened and sealed on this device alone (email-sealed), with the key it keeps of
//! each address (`keys.rs`), which reaches it through the address's sealed conversation (`member.rs`).

#[macro_use(say)]
extern crate view as _;

mod address;
mod body;
mod codes;
mod draft;
mod inbox;
mod inboxes;
mod kept;
mod keys;
mod letters;
mod member;
mod notifier;
mod opens;
mod pane;
mod people;
mod proof;
mod read;
mod route;
mod send;
mod shortcuts;
mod talk;
#[cfg(test)]
mod tests;
mod ui;
mod words;
mod writing;

use std::collections::BTreeMap;

use conversations_sealed::{Entering, Press};
use email_contract::{ID, Letter, MailId, Mailbox, MailboxId, Op, Person, Thread, ThreadId};
use email_sealed::{Ended, Opens, Secrets};
use files_sealed::settings::Shared;
use mls_view::ready;
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Found, Principal};
use view::methods::{
    ChainHeads, FileSaveBytes, HostVisible, Hosted, KeyState, SaveBytes, WatchKey, refusal,
};
use view::nobody::Nobody;
use view::prelude::*;
use view::unsent::Records;

use address::{Asking, Deciding};
use draft::{Draft, Sent};
use inbox::{Inbox, Looks};
use inboxes::{Menu, Pane};
use keys::Keeper;
use member::{InApp, Mailboxes, Slot};
use people::Picking;
use proof::Proof;
use route::{Listed, Route};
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
    /// The list that stands beside a page, and under it.
    listed: Listed,
    /// What is written and not sent, by the name its route knows it by.
    #[serde(skip)]
    drafts: BTreeMap<String, Draft>,
    #[serde(skip)]
    records: Records,
    address: TextField,
    reader: Option<Reader>,
    whose: view::Whose,
    /// How its reader has their inboxes stand, as their devices share it.
    shared: Shared,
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
    /// The addresses its reader reads: all that their mail waits for.
    #[serde(skip)]
    addresses: Reread<Vec<Mailbox>>,
    /// Every address of the network, for one who owns it.
    #[serde(skip)]
    every: Reread<Option<Vec<Mailbox>>>,
    /// The address the page or its list is of where no list of addresses holds it: one that appeared
    /// under an ending.
    #[serde(skip)]
    named: Reread<Option<Mailbox>>,
    /// The pinned addresses that appeared under an ending.
    #[serde(skip)]
    pinned: Reread<Vec<Mailbox>>,
    /// How many threads of each address shown are new, and of which that was asked.
    #[serde(skip)]
    unread: Reread<BTreeMap<MailboxId, u64>>,
    #[serde(skip)]
    counted: Vec<MailboxId>,
    #[serde(skip)]
    domains: Reread<Vec<String>>,
    #[serde(skip)]
    slot: Slot,
    #[serde(skip)]
    entering: Entering,
    #[serde(skip)]
    press: Press,
    /// Whether a pass its reader pressed for is on its way.
    #[serde(skip)]
    is_opening: bool,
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
    /// What is looked for in the list, while its field is open.
    #[serde(skip)]
    looks: Option<Looks>,
    #[serde(skip)]
    pane: Pane,
    #[serde(skip)]
    menu: Option<Menu>,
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
    const PLACES: &'static [view::Place] = &[view::Place {
        route: "add",
        icon: "icons/mail-plus.svg",
        name: crate::sentences::add_address.english(),
    }];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);
    const SHORTCUTS: &'static [view::Shortcut] = shortcuts::SHORTCUTS;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.people = Found::who_answer();
        view::Visits::follow_links(cx, |view| &mut view.visits, Route::of, Self::go);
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
        Records::follow(cx);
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
view::export_notifier!(notifier::EmailDevices);

impl Email {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        let reader = Reader {
            chain: session.chain_id.clone(),
            signer: design::unhex(&session.signer).unwrap_or_default(),
            account: session.account,
        };
        let is_here = self.reader.as_ref() == Some(&reader);
        let shares = self.shared.loaded() || self.shared.loading();
        if is_here && shares {
            return;
        }
        if somebody_else {
            self.records.starts_anew();
            *self = Self {
                records: std::mem::take(&mut self.records),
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
        self.load_kept(&session, cx);
        if is_here {
            return;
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
        self.press = Press::given();
        (self.inbox, self.talk) = (None, None);
        self.addresses = Reread::default();
        self.every = Reread::default();
        self.named = Reread::default();
        self.pinned = Reread::default();
        (self.unread, self.counted) = (Reread::default(), Vec::new());
        self.read_addresses(cx);
        self.read_every_address(cx);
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

    fn read_every_address(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.every,
            |_, reading| read::every_address(reading.host(), me),
            Self::read_every_address,
            |view, cx| {
                view.read_named(cx);
                view.open_places(cx);
                cx.notify();
            },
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
        self.keep_keys(self.mine().cloned().collect(), cx);
        self.read_named(cx);
        self.read_pinned(cx);
        self.open_places(cx);
        cx.notify();
    }

    /// The address the page or its list is of, where the list of addresses does not hold it: one that is
    /// pinned too, so that it stays open once it is not.
    fn unlisted(&self) -> Option<MailboxId> {
        let mut shown = [self.route.mailbox(), self.listed.of].into_iter().flatten();
        shown.find(|id| self.listed_addresses().all(|it| it.id != *id))
    }

    fn read_named(&mut self, cx: &mut Context<Self>) {
        let unlisted = self.unlisted();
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

    /// Whether the page or its list is of an address that nothing read so far holds.
    fn is_of_an_unknown(&self) -> bool {
        let mut shown = [self.route.mailbox(), self.listed.of].into_iter().flatten();
        shown.any(|id| self.mailbox(id).is_none())
    }

    /// Whether the page is drawn from every address of the network: it tells of them, or its reader's
    /// own hold nothing of what it shows.
    fn shows_every_address(&self) -> bool {
        self.route.manages() || self.mine().next().is_none() || self.is_of_an_unknown()
    }

    fn is_reading_addresses(&self) -> bool {
        self.addresses.ready().is_none()
            || (self.shows_every_address() && self.every.is_loading())
            || (self.is_of_an_unknown() && self.named.is_loading())
    }

    fn unread_addresses(&self) -> Option<&Error> {
        let every = self.every.failed().filter(|_| self.shows_every_address());
        let named = self.named.failed();
        self.addresses.failed().or(named).or(every)
    }

    /// The addresses its reader sees: those they read, and for an owner of the network every one.
    fn mailboxes(&self) -> &[Mailbox] {
        let every = self.every.ready().and_then(Option::as_deref);
        every.unwrap_or_else(|| self.addresses.ready().map_or(&[], Vec::as_slice))
    }

    /// The addresses a list holds: the reader's own, and every one an owner of the network sees.
    fn listed_addresses(&self) -> impl Iterator<Item = &Mailbox> {
        self.mine().chain(self.mailboxes())
    }

    fn owns(&self) -> bool {
        self.every.ready().is_some_and(Option::is_some)
    }

    fn reads(&self, mailbox: &Mailbox) -> bool {
        let me = self.account();
        me.is_some_and(|me| mailbox.readers.contains(&me))
    }

    /// The addresses this account reads.
    fn mine(&self) -> impl Iterator<Item = &Mailbox> {
        self.addresses.ready().into_iter().flatten()
    }

    fn mailbox(&self, id: MailboxId) -> Option<&Mailbox> {
        let named = self.named.ready().into_iter().flatten();
        let pinned = self.pinned.ready().into_iter().flatten();
        let mut all = self.listed_addresses().chain(pinned).chain(named);
        all.find(|mailbox| mailbox.id == id)
    }

    fn home_of(&self, mailbox: MailboxId) -> MailboxId {
        self.mailbox(mailbox).map_or(mailbox, Mailbox::home)
    }

    /// The address the page is of.
    fn at(&self) -> Option<&Mailbox> {
        self.mailbox(self.route.mailbox()?)
    }

    /// The addresses whose keys open the mail of the list.
    fn homes_listed(&self) -> Vec<MailboxId> {
        match self.listed.of {
            Some(of) => vec![self.home_of(of)],
            None => self.mine().map(|mailbox| mailbox.id).collect(),
        }
    }

    /// The address whose details are open.
    fn detailed(&self) -> Option<&Mailbox> {
        match self.route {
            Route::People(mailbox) | Route::ManageOne(mailbox) => self.mailbox(mailbox),
            _ => None,
        }
    }

    fn keep_keys(&mut self, read: Vec<Mailbox>, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        self.keepers
            .retain(|id, _| read.iter().any(|mailbox| mailbox.id == *id));
        for mailbox in read {
            let id = mailbox.id;
            if self.keepers.contains_key(&id) {
                continue;
            }
            let slot = self.slot.clone();
            let keeper = cx.new(|cx| Keeper::of(mailbox, me, slot, cx));
            cx.observe(&keeper, move |view, _, cx| view.key_moved(id, cx))
                .detach();
            self.keepers.insert(id, keeper);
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
                Err(refusal) => view.entered(me, Err(refusal), cx),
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
        if by_hand {
            self.is_opening = true;
            cx.notify();
        }
        cx.land(entering, move |view, kept, cx| {
            view.is_opening &= !by_hand;
            cx.notify();
            view.entered(me, kept, cx);
        })
        .detach();
    }

    /// Its reader's press, which opens their mail on this device where an app on the same key has it.
    fn open_here(&mut self, cx: &mut Context<Self>) {
        for keeper in self.keepers.values().cloned().collect::<Vec<_>>() {
            keeper.update(cx, Keeper::press);
        }
        self.enter(true, cx);
    }

    /// Opening Email takes this device's own place back once. It starts nothing over another live
    /// device, which lets this one in with Email closed there.
    fn entered(&mut self, me: u64, kept: Result<Ended, Error>, cx: &mut Context<Self>) {
        if self.account() != Some(me) {
            return;
        }
        if let Err(refusal) = &kept {
            cx.log_refused("this device's place in its account", refusal);
        }
        let entering = Entering::of(&kept);
        let takes_its_place = entering != Entering::Waiting && self.press.is_used_by(&entering);
        if takes_its_place {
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

    fn secrets(&self, home: MailboxId) -> Option<Secrets> {
        self.keepers.get(&home)?.get().secrets().cloned()
    }

    fn opens(&self, mailbox: MailboxId) -> Option<Opens> {
        let chain = &self.reader.as_ref()?.chain;
        let mailbox = self.mailbox(mailbox)?;
        let secrets = self.secrets(mailbox.home())?;
        Some(Opens::of(chain, &mailbox.address, secrets))
    }

    fn key_moved(&mut self, home: MailboxId, cx: &mut Context<Self>) {
        if let Some(inbox) = self
            .inbox
            .clone()
            .filter(|_| self.homes_listed().contains(&home))
        {
            let secrets = self.secrets(home);
            inbox.update(cx, |inbox, cx| inbox.opens_with(home, secrets, cx));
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
        self.listed = self.route.listed().unwrap_or(self.listed);
        if self.route.writes() {
            let draft = self.drafts.entry(self.route.letter()).or_default();
            draft.from = self.route.mailbox();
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
        self.open_inbox(cx);
        self.open_talk(cx);
    }

    fn reads_its_list(&self) -> bool {
        match self.listed.of {
            None => (self.addresses.ready()).is_none_or(|mine| !mine.is_empty()),
            Some(of) => self.mailbox(of).is_some_and(|mailbox| self.reads(mailbox)),
        }
    }

    fn open_inbox(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader.clone().filter(|_| self.reads_its_list());
        let Some(Reader {
            chain,
            account: Some(me),
            ..
        }) = reader
        else {
            self.inbox = None;
            return;
        };
        let listed = self.listed;
        let is_open = |inbox: &Entity<Inbox>| inbox.get().listed == listed;
        if self.inbox.as_ref().is_some_and(is_open) {
            return;
        }
        let homes = self.homes_listed().into_iter();
        let secrets = homes.filter_map(|home| Some((home, self.secrets(home)?)));
        let secrets: BTreeMap<MailboxId, Secrets> = secrets.collect();
        (self.stand, self.looks) = Default::default();
        self.inbox = Some(cx.new(|cx| Inbox::of(listed, (&chain, me), secrets, cx)));
    }

    fn open_talk(&mut self, cx: &mut Context<Self>) {
        let at = self.at().filter(|at| self.reads(at)).map(|at| at.id);
        let place = at.zip(self.route.thread());
        let (Some(me), Some(place)) = (self.account(), place) else {
            self.talk = None;
            return;
        };
        let is_open = |talk: &Entity<Talk>| talk.get().thread == place.1;
        if !self.talk.as_ref().is_some_and(is_open) {
            let (opens, is_visible) = (self.opens(place.0), self.is_visible);
            self.talk = Some(cx.new(|cx| Talk::of(place, me, opens, is_visible, cx)));
        }
    }

    fn is_shown(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.is_visible = visible;
        if let Some(talk) = self.talk.clone() {
            talk.update(cx, |talk, cx| talk.is_shown(visible, cx));
        }
    }

    /// Whether the open list is one to come to this page from, so that it stays beside it.
    fn list_leads_to(&self, route: &Route) -> bool {
        let Some(mailbox) = route.mailbox() else {
            return true;
        };
        let Listed { of, archived } = self.listed;
        let is_of_it = of.is_none_or(|of| of == mailbox || of == self.home_of(mailbox));
        let Some(thread) = route.thread() else {
            return is_of_it || self.listed_addresses().any(|it| it.id == mailbox);
        };
        let holds = |inbox: &Entity<Inbox>| {
            let inbox = inbox.get();
            inbox.threads.rows().iter().any(|row| row.id == thread)
        };
        (is_of_it && !archived) || self.inbox.as_ref().is_some_and(holds)
    }

    fn go(&mut self, route: Route, cx: &mut Context<Self>) {
        self.refused = None;
        if route != self.route {
            (self.picking, self.asking) = (None, None);
            (self.proof, self.menu) = (None, None);
            let listed = match self.list_leads_to(&route) {
                true => self.listed,
                false => Listed::default(),
            };
            let listed = route.listed().unwrap_or(listed);
            if listed != self.listed {
                self.pane.over = None;
                self.names_are_shown(cx);
            }
            (self.listed, self.route) = (listed, route);
            let named = self.named.ready().into_iter().flatten().next();
            if named.is_none_or(|named| self.unlisted() != Some(named.id)) {
                self.named = Reread::default();
            }
            self.drafts.retain(|_, draft| !draft.is_untouched());
        }
        self.open_page(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn select(&mut self, thread: &Thread, cx: &mut Context<Self>) {
        self.names_the_address_of(thread);
        self.stand = self.stand.goes_to(ui::row_id(thread.id), self.stand.at());
        self.go(Route::Thread(thread.mailbox, thread.id), cx);
    }

    fn open_row(&mut self, id: ThreadId, cx: &mut Context<Self>) {
        let row = self.inbox.as_ref().and_then(|inbox| {
            let inbox = inbox.get();
            let row = inbox.threads.rows().iter().find(|row| row.id == id);
            row.cloned()
        });
        if let Some(thread) = row {
            self.select(&thread, cx);
        }
    }

    /// How many pages the route stands over a list.
    fn depth(&self) -> usize {
        match self.route {
            Route::All | Route::AllArchive | Route::Inbox(_) | Route::Archive(_) => 0,
            Route::Manage | Route::People(_) | Route::Thread(..) | Route::Write(..) => 1,
            Route::ManageOne(_) | Route::AddAddress => 2,
        }
    }

    /// The page under the one the route is at.
    fn under(&self) -> Route {
        match self.route {
            Route::ManageOne(_) | Route::AddAddress => Route::Manage,
            _ => self.listed.route(),
        }
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let route = std::str::from_utf8(place).ok().and_then(Route::of);
        self.go(route.unwrap_or_default(), cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (self.depth(), self.route.path().into_bytes())
    }

    /// Goes a step back from what the reader is at, the list among it where that is on screen.
    fn step_back(&mut self, sees_list: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.proven().is_some() {
            return self.close_proof(cx);
        }
        if self.asking.is_some() {
            return self.asks(None, cx);
        }
        if sees_list && self.has_over_the_list() {
            return self.leave_over_the_list(window, cx);
        }
        match self.visits.pops(self.depth()) {
            true => {
                self.visits.replaces();
                self.go(self.under(), cx);
            }
            false => self.visits.back(cx),
        }
    }

    /// Whether the pane of inboxes or the field of the search was opened over the list from the page that
    /// is open, or from one as deep: what was opened since is left before it.
    fn has_over_the_list(&self) -> bool {
        let looks = self.looks.as_ref().map(|looks| looks.over);
        let mut over = [self.pane.over, looks].into_iter().flatten();
        over.any(|over| self.depth() <= over)
    }

    fn leave_over_the_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.pane.is_open() {
            true => self.show_inboxes(false, window, cx),
            false => self.look_for_mail(false, window, cx),
        }
    }

    /// Opens or closes the field over the list, which finds among what this device opened, and gives it
    /// the keys or gives them back to what opened it.
    fn look_for_mail(&mut self, is_open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.looks = is_open.then(|| Looks {
            over: self.depth(),
            field: TextField::default(),
        });
        self.looks_changed(cx);
        window.focus(match is_open {
            true => ui::LOOKS,
            false => ui::OPENS_SEARCH,
        });
    }

    fn looks_changed(&mut self, cx: &mut Context<Self>) {
        let sought = self
            .looks
            .as_ref()
            .map(|looks| looks.field.text().to_owned());
        if let Some(inbox) = self.inbox.clone() {
            let sought = sought.unwrap_or_default();
            inbox.update(cx, |inbox, cx| inbox.looks_for(&sought, cx));
        }
        self.stand = design::Stand::default();
        cx.notify();
    }

    fn show_list(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go(self.under(), cx);
    }

    /// Leaves the page for the one under it, wherever the reader came from.
    fn leave_page(&mut self, cx: &mut Context<Self>) {
        self.go(self.under(), cx);
    }

    /// The address of an inbox, or of every inbox at once, and of a mail in it.
    fn link_to(&self, mailbox: Option<MailboxId>, thread: Option<ThreadId>) -> Option<String> {
        let chain = &self.reader.as_ref()?.chain;
        let path: Vec<String> = [mailbox, thread]
            .iter()
            .flatten()
            .map(u64::to_string)
            .collect();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(chain, email_contract::PROGRAM, &path)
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
        let name = self.route.letter();
        let Some(mailbox) = self.at().cloned() else {
            return;
        };
        let (Some(draft), Some(opens)) = (self.drafts.get(&name), self.opens(mailbox.id)) else {
            return;
        };
        if draft.waits() {
            return;
        }
        let written = self.written(draft, &mailbox.address);
        let Some(draft) = self.drafts.get_mut(&name) else {
            return;
        };
        draft.refused = None;
        match written {
            Err(said) => draft.refused = Some(said),
            Ok((thread, letter)) => {
                let went_under = draft.went_under(mailbox.id, &letter);
                if went_under.is_none() {
                    draft.asking = None;
                }
                let leaving = Leaving {
                    mailbox,
                    opens,
                    thread,
                    letter,
                };
                let host = cx.host();
                let id = async move {
                    match went_under {
                        Some(id) => Ok(id),
                        None => email_sealed::letter_id(&host).await,
                    }
                };
                draft.out =
                    Some(cx.land(id, move |view, id, cx| view.leaves(&name, leaving, id, cx)));
            }
        }
        cx.notify();
    }

    /// Sends a letter under its id, which its record holds from before anything of it leaves.
    fn leaves(
        &mut self,
        name: &str,
        leaving: Leaving,
        id: Result<[u8; ID], Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.drafts.get_mut(name) else {
            return;
        };
        match id {
            Err(refusal) => {
                draft.out = None;
                draft.refused = Some(design::sentence(&refusal));
            }
            Ok(id) => {
                draft.goes(leaving.mailbox.id, id, &leaving.letter);
                let (name, sent) = (name.to_owned(), send::letter(cx.host(), leaving, id));
                draft.out = Some(cx.hear(sent, move |view, went, cx| view.went(&name, went, cx)));
            }
        }
        cx.notify();
    }

    fn went(&mut self, name: &str, went: Went, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get_mut(name) else {
            return;
        };
        draft.out = None;
        match went {
            Went::Refused(said) => {
                draft.refused = Some(said);
                if draft.asking.is_none() {
                    draft.sent = None;
                }
            }
            Went::Unknown => self.ask_after(name, cx),
            Went::Kept(mail) => self.is_kept(name, mail, cx),
        }
        cx.notify();
    }

    /// Asks whether the network keeps a letter nobody answered for, until it does.
    fn ask_after(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get_mut(name) else {
            return;
        };
        let Some(Sent { mailbox, id, .. }) = draft.sent else {
            return;
        };
        let name = name.to_owned();
        draft.asking = Some(cx.keep(
            move |_, reading| {
                let host = reading.host();
                async move { email_sealed::kept_as(&host, mailbox, id).await }
            },
            move |view, kept, cx| {
                if let Err(refusal) = &kept {
                    cx.log_refused("whether a letter went", refusal);
                }
                if let Ok(Some(mail)) = kept {
                    view.is_kept(&name, mail, cx);
                } else if let Some(draft) = view.drafts.get_mut(&name) {
                    draft.refused = Some(say!(nobody_said_it_went).to_owned());
                }
                cx.notify();
            },
        ));
    }

    /// Lets go of a letter the network keeps, and leads from the page it was written on to its thread.
    /// What was written in it since is its writer's still, and stays.
    fn is_kept(&mut self, name: &str, mail: MailId, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get_mut(name) else {
            return;
        };
        let Some((mailbox, true)) = draft.ends() else {
            return;
        };
        let thread = std::mem::take(draft).thread.unwrap_or(mail);
        if self.route.letter() == name && matches!(self.route, Route::Write(..)) {
            self.visits.replaces();
            self.go(Route::Thread(mailbox, thread), cx);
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
        self.drafts.entry(route.letter()).or_insert(draft);
        self.go(route, cx);
    }

    /// Has the answer being written go to these others on the mail too, or to who wrote it alone.
    fn turn_others(&mut self, others: &[Person], cx: &mut Context<Self>) {
        if let Some(draft) = self.drafts.get_mut(&self.route.letter()) {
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
