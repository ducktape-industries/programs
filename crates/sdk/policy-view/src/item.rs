//! "Who can edit" on one item a view keeps, alike in every view that links it: whose it is and its
//! policy, and for its owner the sheets that give it another of their policies and transfer it. An item is
//! an entity (`Editing`) its view keeps through a `Held`.
use std::cell::Ref;

use ::program::Act;
use identity_role::{Kind, Known, Reference, Which, name};
use ownership_role::{
    Letting, Of, Owned, Party, Policy, PolicyId, WhichGroup, WhichMembers, act, ask,
};
use store::PageRequest;
use view::accounts::Names;
use view::design::{Kind as ButtonKind, Ladder};
use view::host::Error;
use view::prelude::*;
use view::{AppContext, Div, Stateful};

use crate::facts::{Facts, parties};
use crate::{Holdings, Screens, holdings, named, party, writers};

// The row's title, and the menu item a view opens its sheet from.
pub const WHO: Words = crate::sentences::who_can_edit;
const READING: Words = crate::sentences::reading_who_can_edit_it;
const UNDER: Words = crate::sentences::under_this_policy;
pub(crate) const BEFORE: Words = crate::sentences::anyone_no_policy_yet;
const POLICIES: Words = crate::sentences::reading_your_policies;
const RELINK_HELP: Words = crate::sentences::pick_policy_that_says_who;
const TRANSFER_HELP: Words = crate::sentences::who_should_own_it_their;
const PERSON: Words = crate::sentences::new_owner;
const EMPTY: Words = crate::sentences::type_name_or_account_number;
const NOBODY: Words = crate::sentences::no_account_goes_by_that;
const SEVERAL: Words = crate::sentences::several_accounts_go_by_that;
const WORKING: Words = crate::sentences::working;
const FINDING: Words = crate::sentences::finding;
const CANCEL: Words = crate::sentences::cancel;

// An item a view keeps: the program and the key ownership records it under, and what a person
// calls it ("#general", "this message").
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub program: String,
    pub key: Vec<u8>,
    pub label: Label,
}

/// What an item is called: the name everyone gives it or, where it has none, words in its reader's language.
#[derive(Clone, Debug, PartialEq)]
pub enum Label {
    Name(String),
    Words(Words),
}

impl Label {
    pub(crate) fn said(&self) -> &str {
        match self {
            Label::Name(name) => name,
            Label::Words(words) => words.said(),
        }
    }

    pub(crate) fn kept(&self) -> String {
        view::sentence::in_english(|| self.said().to_owned())
    }
}

impl Item {
    fn is(&self, other: &Item) -> bool {
        self.program == other.program && self.key == other.key
    }
}

// What ownership says of an item, read whole: whose it is and the policy that governs it (none for an
// item from before policies), the names of the accounts and groups they name, whether the reader owns
// it, whether they may change it (`None` with no record: the view keeps the rule it had before
// policies), and where those it names have their pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub owned: Option<Owned>,
    pub names: Names,
    pub owns: bool,
    pub admits: Option<bool>,
    pub screens: Screens,
}

// One item, whoever shows it: what is read of it, the sheet open on it, and the write sent from
// one. An answer lands here, so it is never told of another item.
struct Editing {
    item: Item,
    // whom `standing` was read for
    reader: Option<Party>,
    standing: Reread<Standing>,
    open: Open,
    // the owner's policies, read when Change policy… opens
    holdings: Reread<Holdings>,
    person: TextField,
    write: Write,
}

// The sheet open on the item: what its row says and the policy that governs it, the owner's policies to
// give it another of, or the transfer.
enum Open {
    Nothing,
    About,
    Relink,
    Transfer(Transfer),
}

// A transfer asks for a person, finds them, then confirms by their name.
enum Transfer {
    Asked { problem: Option<String> },
    Finding { _lookup: Task<()> },
    Found(Party, String),
}

enum Write {
    Nothing,
    Landed,
    Sent { _answer: Task<()> },
    Refused(String),
}

// The item a view shows "Who can edit" for, and those it left while a write of theirs was out:
// each keeps its outcome until it is shown again.
#[derive(Default)]
pub struct Held {
    shown: Option<Entity<Editing>>,
    left: Vec<Entity<Editing>>,
}

impl Held {
    // `item` is the one shown, for `reader`: read when it is another item or reader than the one
    // held, else only its words are kept.
    pub fn hold<V: 'static>(&mut self, item: Item, reader: Option<Party>, cx: &mut Context<V>) {
        if let Some(shown) = &self.shown {
            let (same, named) = {
                let shown = shown.get();
                (shown.is(&item, &reader), shown.item.label == item.label)
            };
            if same {
                if !named {
                    shown.as_mut().item = item;
                }
                return;
            }
        }
        self.leave();
        let left = (self.left.iter()).position(|left| left.get().is(&item, &reader));
        self.shown = Some(match left {
            Some(at) => self.left.remove(at),
            None => cx.new(|cx| Editing::new(item, reader, cx)),
        });
        cx.notify();
    }

    // No item is shown any more.
    pub fn let_go<V: 'static>(&mut self, cx: &mut Context<V>) {
        if self.shown.is_some() {
            self.leave();
            cx.notify();
        }
    }

    fn leave(&mut self) {
        let owed = |left: &Entity<Editing>| {
            matches!(left.get().write, Write::Sent { .. } | Write::Refused(_))
        };
        self.left.retain(owed);
        let Some(shown) = self.shown.take() else {
            return;
        };
        let sent = matches!(shown.get().write, Write::Sent { .. });
        if sent {
            shown.as_mut().open = Open::Nothing;
            self.left.push(shown);
        }
    }

    // What ownership says of `item`, once read; `None` for an item not held.
    pub fn standing(&self, item: &Item) -> Option<Ref<'_, Standing>> {
        let shown = self.shown.as_ref()?.get();
        Ref::filter_map(shown, |shown| {
            shown.standing.ready().filter(|_| shown.item.is(item))
        })
        .ok()
    }

    // Whether its policy lets the reader change `item`, once read; `None` before then, and for an
    // item with no record.
    pub fn admits(&self, item: &Item) -> Option<bool> {
        self.standing(item)?.admits
    }

    pub fn owns(&self, item: &Item) -> bool {
        self.standing(item).is_some_and(|standing| standing.owns)
    }

    pub fn sheet_is_open(&self) -> bool {
        (self.shown.as_ref()).is_some_and(|shown| !matches!(shown.get().open, Open::Nothing))
    }

    // The sheet over the row, for an item whose row is not drawn: opened from a menu.
    pub fn open_sheet<C: AppContext>(&self, cx: &mut C) {
        if let Some(shown) = &self.shown {
            shown.update(cx, Editing::open_about);
        }
    }

    // The sheet closes (its Cancel, a dismiss, Back) and a write in flight keeps going; whether
    // one was open.
    pub fn close_sheet<C: AppContext>(&self, cx: &mut C) -> bool {
        let is_open = self.sheet_is_open();
        if let Some(shown) = self.shown.as_ref().filter(|_| is_open) {
            shown.update(cx, |shown, cx| shown.close(cx));
        }
        is_open
    }

    pub fn row(&self, id: &str, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
        self.row_titled(id, WHO.said(), ladder, theme)
    }

    // The row under its own title, for an item whose policy decides something else than an edit
    // ("Who can start its conversations").
    pub fn row_titled(
        &self,
        id: &str,
        title: &'static str,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Option<Stateful<Div>> {
        let editing = self.shown.as_ref()?;
        let shown = editing.get();
        let refused = match (&shown.open, &shown.write) {
            (Open::Nothing, Write::Refused(problem)) => Some(problem.clone()),
            _ => None,
        };
        let words = format!("{id}/words");
        let words = match shown.what_stands() {
            Some(said) => caption(said, ladder, theme).id(words),
            None => to_come(words, ladder, theme),
        };
        let words = match shown.write {
            Write::Landed => design::announced(words),
            Write::Nothing | Write::Sent { .. } | Write::Refused(_) => words,
        };
        let again = shown.standing.failed().map(|_| {
            let (id, retry) = (format!("{id}/retry"), press(editing, Editing::read));
            design::button(id, design::TRY_AGAIN, ladder, theme, retry)
                .kind(ButtonKind::Outline)
                .small()
        });
        let row = row_telling(id, title, words, refused, ladder, theme).children(again);
        if !(shown.owns() || shown.governed()) {
            return Some(row);
        }
        Some(
            row.role(Role::Button)
                .focusable()
                .on_click(press(editing, Editing::open_about))
                .child(design::chevron(ladder, theme)),
        )
    }

    // The sheet open over the view, if one is: `id` leads every id in it.
    pub fn sheet(
        &self,
        id: &str,
        chain: &str,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Option<AnyElement> {
        let editing = self.shown.as_ref()?;
        let shown = editing.get();
        let drawn = Drawn {
            editing,
            shown: &shown,
            id,
            chain,
            ladder,
            theme,
        };
        let read = shown.standing.ready().is_some();
        let key = format!("{id}/sheet");
        let (sheet, body) = match &shown.open {
            Open::Nothing => return None,
            Open::Relink if read => (
                design::changing_sheet(key, relink_title(&shown.item), ladder, theme),
                drawn.relinking(),
            ),
            Open::Transfer(transfer) if read => (
                design::sheet(key, transfer_title(&shown.item), ladder, theme),
                drawn.transferring(transfer),
            ),
            Open::About | Open::Relink | Open::Transfer(_) => (
                design::changing_sheet(key, about_title(&shown.item), ladder, theme),
                drawn.about(),
            ),
        };
        let close = editing.clone();
        let sheet = sheet
            .on_dismiss(move |_: &(), _, cx| close.update(cx, Editing::close))
            .child(body);
        Some(sheet.into_any_element())
    }
}

fn press(
    editing: &Entity<Editing>,
    pressed: impl Fn(&mut Editing, &mut Context<Editing>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let editing = editing.clone();
    move |_, _, cx| editing.update(cx, |editing, cx| pressed(editing, cx))
}

impl Editing {
    fn new(item: Item, reader: Option<Party>, cx: &mut Context<Self>) -> Self {
        let mut editing = Editing {
            item,
            reader,
            standing: Reread::default(),
            open: Open::Nothing,
            holdings: Reread::default(),
            person: TextField::default(),
            write: Write::Nothing,
        };
        editing.read(cx);
        editing
    }

    fn is(&self, item: &Item, reader: &Option<Party>) -> bool {
        self.item.is(item) && self.reader == *reader
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let (item, reader) = (self.item.clone(), self.reader.clone());
        cx.reread_then(
            self,
            |editing| &mut editing.standing,
            |_, reading| standing(reading.host(), item, reader),
            |editing, cx| editing.read(cx),
            Editing::give_way,
        );
    }

    // An item handed over while its owner's sheets stood open is no longer theirs to change: the
    // sheet says whose it is now. The answer to a write still out closes or keeps its own sheet.
    fn give_way(&mut self, cx: &mut Context<Self>) {
        let changes_it = matches!(self.open, Open::Relink | Open::Transfer(_));
        let handed_over = (self.standing.ready()).is_some_and(|standing| !standing.owns);
        let gives_way = changes_it && handed_over && !self.sending();
        if gives_way {
            self.open_about(cx);
        }
    }

    fn owned(&self) -> Option<&Owned> {
        self.standing.ready()?.owned.as_ref()
    }

    fn owns(&self) -> bool {
        (self.standing.ready()).is_some_and(|standing| standing.owns)
    }

    fn governed(&self) -> bool {
        self.owned().is_some()
    }

    fn sending(&self) -> bool {
        matches!(self.write, Write::Sent { .. })
    }

    fn open_about(&mut self, cx: &mut Context<Self>) {
        self.open = Open::About;
        cx.notify();
    }

    fn open_relink(&mut self, cx: &mut Context<Self>) {
        self.try_again();
        self.open = Open::Relink;
        self.read_holdings(cx);
        cx.notify();
    }

    fn open_transfer(&mut self, cx: &mut Context<Self>) {
        self.try_again();
        self.person.reset("");
        self.open = Open::Transfer(Transfer::Asked { problem: None });
        cx.notify();
    }

    fn try_again(&mut self) {
        if !self.sending() {
            self.write = Write::Nothing;
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = Open::Nothing;
        self.try_again();
        cx.notify();
    }

    fn read_holdings(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.owned().map(|owned| owned.owner.clone()) else {
            return;
        };
        cx.reread(
            self,
            |editing| &mut editing.holdings,
            |_, reading| holdings(reading.host(), owner),
            |editing, cx| editing.read_holdings(cx),
        );
    }

    fn relink(&mut self, policy: PolicyId, cx: &mut Context<Self>) {
        if self.owned().is_some_and(|owned| owned.policy == policy) {
            return self.close(cx);
        }
        let held = self.holdings.ready();
        let Some(policy) = held.and_then(|held| held.policy(policy)) else {
            return;
        };
        let act = act::LetWrite {
            program: self.item.program.clone(),
            key: self.item.key.clone(),
            name: policy.name.clone(),
            to: Letting::Whole(policy.write.clone()),
            like: Some(policy.id),
        };
        self.send(act, cx);
    }

    // The account typed in the Transfer sheet, found: the sheet asks to confirm it next.
    fn find_owner(&mut self, cx: &mut Context<Self>) {
        let asks = matches!(self.open, Open::Transfer(Transfer::Asked { .. }));
        if !asks || self.sending() {
            return;
        }
        let typed = self.person.text().trim().to_owned();
        let step = match typed.is_empty() {
            true => Transfer::Asked {
                problem: Some(EMPTY.to_owned()),
            },
            false => {
                let found = transfer_to(cx.host(), typed);
                let lookup = cx.land(found, |editing, found, cx| {
                    let problem = match found {
                        Ok(Found::Party(party, name)) => {
                            editing.open = Open::Transfer(Transfer::Found(party, name));
                            return cx.notify();
                        }
                        Ok(Found::Nobody) => NOBODY.to_owned(),
                        Ok(Found::Several) => SEVERAL.to_owned(),
                        Err(refusal) => design::sentence(&refusal),
                    };
                    let problem = Some(problem);
                    editing.open = Open::Transfer(Transfer::Asked { problem });
                    cx.notify();
                });
                Transfer::Finding { _lookup: lookup }
            }
        };
        self.open = Open::Transfer(step);
        cx.notify();
    }

    fn transfer(&mut self, cx: &mut Context<Self>) {
        let Open::Transfer(Transfer::Found(to, _)) = &self.open else {
            return;
        };
        let act = act::Transfer {
            program: self.item.program.clone(),
            key: self.item.key.clone(),
            to: to.clone(),
        };
        self.send(act, cx);
    }

    fn send<A: Act>(&mut self, act: A, cx: &mut Context<Self>) {
        if self.sending() {
            return;
        }
        let sent = cx.host().act(act);
        let answer = cx.hear(sent, |editing, ended, cx| {
            editing.write = match design::ended(&ended) {
                Some(problem) => Write::Refused(problem),
                None => Write::Landed,
            };
            let sent_from = matches!(
                editing.open,
                Open::Relink | Open::Transfer(Transfer::Found(..))
            );
            let is_done_there = sent_from && matches!(editing.write, Write::Landed);
            if is_done_there {
                editing.open = Open::Nothing;
            }
            editing.give_way(cx);
            cx.notify();
        });
        self.write = Write::Sent { _answer: answer };
        cx.notify();
    }

    fn what_stands(&self) -> Option<String> {
        match &*self.standing {
            Loadable::Ready(standing) | Loadable::Reloading(standing, _) => {
                Some(about(standing, self.reader.as_ref()))
            }
            Loadable::Failed(refusal) => Some(design::sentence(refusal)),
            Loadable::Idle | Loadable::Loading(_) => None,
        }
    }
}

// What ownership says of `item`, for `reader`.
pub async fn standing(host: Host, item: Item, reader: Option<Party>) -> Result<Standing, Error> {
    let account = match &reader {
        Some(reader) => acting_account(&host, reader).await?,
        None => None,
    };
    let asked = host.query(ask::Rule {
        of: Of::Item {
            program: item.program,
            key: item.key,
        },
        lets: account.into_iter().collect(),
    });
    let (owned, screens) = futures::try_join!(asked, Screens::here(&host))?;
    let owned = owned.map(ownership_role::read).transpose()?;
    let named = named(&host, owned.iter().flat_map(named_by));
    let owns = async {
        match (&owned, &reader) {
            (Some(owned), Some(reader)) => owns(&host, &owned.owner, reader, account).await,
            _ => Ok(false),
        }
    };
    let (names, owns) = futures::try_join!(named, owns)?;
    let admits = (owned.as_ref()).map(|owned| owns || !owned.lets.is_empty());
    Ok(Standing {
        owned,
        names,
        owns,
        admits,
        screens,
    })
}

fn governing(owned: &Owned) -> Policy {
    Policy {
        id: owned.policy,
        owner: owned.policy_owner.clone(),
        name: owned.name.clone(),
        write: owned.write.clone(),
        retired: owned.retired,
        switched_to: None,
    }
}

fn named_by(owned: &Owned) -> Vec<Party> {
    let mut named = parties(&governing(owned));
    named.push(owned.owner.clone());
    named
}

/// Whether `reader`, who acts as `account`, acts for an item's `owner`.
async fn owns(
    host: &Host,
    owner: &Party,
    reader: &Party,
    account: Option<u64>,
) -> Result<bool, Error> {
    if owner == reader {
        return Ok(true);
    }
    let Some(account) = account else {
        return Ok(false);
    };
    let Party::Group(group) = *owner else {
        return Ok(acting_account(host, owner).await? == Some(account));
    };
    let found = host.query(ask::GroupWith {
        of: WhichGroup::Number(group),
        members: WhichMembers::These(vec![account]),
    });
    let found = found.await?.map(ownership_role::read).transpose()?;
    Ok(found.is_some_and(|group| !group.members.items.is_empty()))
}

async fn acting_account(host: &Host, party: &Party) -> Result<Option<u64>, Error> {
    match party {
        Party::Account(number) => Ok(Some(*number)),
        Party::Program(program) => {
            let are = vec![Reference::Program(program.clone())];
            let known = host.query(identity_role::ask::Who { are }).await?;
            let known = known.into_iter().flatten().find_map(|known| known.read());
            Ok(known.map(|known| known.number))
        }
        Party::Group(_) | Party::Vote => Ok(None),
    }
}

// A party a person typed, by name or number, with the name it goes by.
pub enum Found {
    Party(Party, String),
    Nobody,
    Several,
}

async fn transfer_to(host: Host, typed: String) -> Result<Found, Error> {
    let found = find(host.clone(), typed).await?;
    let Found::Party(owner @ Party::Program(_), _) = found else {
        return Ok(found);
    };
    let names = named(&host, [owner.clone()]).await?;
    let name = party(&owner, &names);
    Ok(Found::Party(owner, name))
}

// The account (or program) `typed` names: `#12` or `12` by number, else every account whose name
// is it, letter case aside.
pub async fn find(host: Host, typed: String) -> Result<Found, Error> {
    let numbered = typed.strip_prefix('#').unwrap_or(&typed).parse::<u64>();
    if let Ok(number) = numbered {
        let names = view::accounts::named(&host, [number]).await?;
        return Ok(match names.faces().next() {
            Some(face) => Found::Party(Party::Account(number), face.called()),
            None => Found::Nobody,
        });
    }
    let wanted = name::key(&typed);
    let starting = host.query(identity_role::ask::Find {
        which: Which::Named {
            starts: typed,
            programs: true,
        },
        page: PageRequest::first(::store::LISTED),
    });
    let starting = starting.await?.accounts.items;
    let known = starting.iter().filter_map(|known| known.read());
    let mut matched = known
        .filter(|known: &Known| name::key(&known.name) == wanted)
        .filter_map(|known| {
            let party = match known.kind()? {
                Kind::System(program) => Party::Program(program),
                Kind::User | Kind::Program { .. } => Party::Account(known.number),
                Kind::Foreign { .. } => return None,
            };
            Some((party, known.name))
        });
    Ok(match (matched.next(), matched.next()) {
        (Some((party, name)), None) => Found::Party(party, name),
        (None, _) => Found::Nobody,
        (Some(_), Some(_)) => Found::Several,
    })
}

// The row saying `words`, with nothing to press: for an item with no record whose program keeps a
// rule of its own until there is one.
pub fn row_saying(
    id: &str,
    title: &'static str,
    words: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let words = caption(words, ladder, theme).id(format!("{id}/words"));
    row_telling(id, title, words, None, ladder, theme)
}

fn row_telling(
    id: &str,
    title: &'static str,
    words: Stateful<Div>,
    refused: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let refused = refused.map(|problem| wrong(format!("{id}/refused"), problem, theme, ladder));
    design::row(id.to_owned(), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(design::lead(
            design::icon("shield", ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(title, ladder, theme))
                .child(words)
                .children(refused),
        )
}

pub fn about(standing: &Standing, reader: Option<&Party>) -> String {
    match &standing.owned {
        Some(owned) => writers(&owned.write, &owned.owner, reader, &standing.names),
        None => BEFORE.to_owned(),
    }
}

fn caption(text: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text)
}

fn to_come(id: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let width = design::placeholder::CAPTION * 0.6;
    let line = design::placeholder::line(ladder.secondary, width, theme.surface_raised);
    design::placeholder::region(id, READING, div().child(line))
}

fn about_title(item: &Item) -> String {
    say!(who_can_edit_label, label = item.label.said())
}

fn relink_title(item: &Item) -> String {
    say!(change_policy_of_label, label = item.label.said())
}

fn transfer_title(item: &Item) -> String {
    say!(transfer_label, label = item.label.said())
}

// The open sheet being drawn.
struct Drawn<'a> {
    editing: &'a Entity<Editing>,
    shown: &'a Editing,
    id: &'a str,
    chain: &'a str,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl Drawn<'_> {
    fn about(&self) -> AnyElement {
        let (id, ladder, theme) = (self.id, self.ladder, self.theme);
        let about = format!("{id}/about");
        let body = match (self.shown.standing.ready(), self.shown.standing.failed()) {
            (Some(standing), _) => match &standing.owned {
                Some(owned) => self.policy(standing, owned).into_any_element(),
                None => line(BEFORE, theme.foreground, ladder)
                    .id(about)
                    .into_any_element(),
            },
            (None, Some(refusal)) => {
                let retry = press(self.editing, Editing::read);
                let why = design::sentence(refusal);
                design::refused(&about, why, ladder, theme, retry).into_any_element()
            }
            (None, None) => {
                let policy = design::coming(about, READING, ladder, theme);
                let policy = policy.facts(design::placeholder::ROWS);
                policy.build().into_any_element()
            }
        };
        let owner = self.shown.owns().then(|| {
            let relink = design::sheet_row(
                format!("{id}/relink"),
                say!(change_policy),
                ladder,
                theme,
                press(self.editing, Editing::open_relink),
            )
            .icon("shield");
            let (editing, person) = (self.editing.clone(), self.person());
            let transfer = design::sheet_row(
                format!("{id}/transfer"),
                say!(transfer_ellipsis),
                ladder,
                theme,
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    editing.update(cx, |editing, cx| editing.open_transfer(cx));
                    window.focus(person.clone());
                },
            )
            .icon("send");
            [relink.into_any_element(), transfer.into_any_element()]
        });
        self.titled("head", about_title(&self.shown.item))
            .child(body)
            .children(self.refused())
            .children(owner.into_iter().flatten())
            .into_any_element()
    }

    /// The policy that governs the item, and the way to its page, which lists everything under it.
    fn policy(&self, standing: &Standing, owned: &Owned) -> Stateful<Div> {
        let (id, ladder, theme) = (self.id, self.ladder, self.theme);
        let policy = governing(owned);
        let facts = Facts {
            policy: &policy,
            reader: self.shown.reader.as_ref(),
            names: &standing.names,
            screens: &standing.screens,
            chain: self.chain,
        };
        let page = standing.screens.policy(self.chain, policy.id);
        let page = page.map(|page| {
            let sheet = self.editing.clone();
            let opens = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                sheet.update(cx, Editing::close);
                cx.host().open_link(&page);
            };
            design::sheet_row(format!("{id}/under"), UNDER.said(), ladder, theme, opens)
                .icon("list")
        });
        div()
            .id(format!("{id}/policy"))
            .flex()
            .flex_col()
            .child(facts.render(id, ladder, theme))
            .children(page)
    }

    fn relinking(&self) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let rows: Vec<AnyElement> = match &*self.shown.holdings {
            Loadable::Ready(holdings) | Loadable::Reloading(holdings, _) => {
                self.relink_rows(holdings)
            }
            Loadable::Failed(refusal) => {
                let retry = press(self.editing, Editing::read_holdings);
                let (id, why) = (format!("{}/relink", self.id), design::sentence(refusal));
                vec![design::refused(&id, why, ladder, theme, retry).into_any_element()]
            }
            Loadable::Idle | Loadable::Loading(_) => {
                let policies =
                    design::coming(format!("{}/relink", self.id), POLICIES, ladder, theme);
                let policies = policies.rows(design::Lead::Nothing, design::placeholder::ROWS);
                vec![policies.build().into_any_element()]
            }
        };
        let sending = self.shown.sending().then(|| {
            let said = line(WORKING, theme.muted, ladder);
            design::announced(said.id(format!("{}/relink/working", self.id)))
        });
        let help = line(RELINK_HELP, theme.muted, ladder).id(format!("{}/relink/help", self.id));
        self.titled("relink/head", relink_title(&self.shown.item))
            .child(design::announced(help))
            .children(rows)
            .children(sending)
            .children(self.refused())
            .into_any_element()
    }

    fn relink_rows(&self, holdings: &Holdings) -> Vec<AnyElement> {
        let linked = self.shown.owned().map(|owned| owned.policy);
        holdings
            .live()
            .map(|policy| {
                let to = policy.id;
                let who = holdings.writers(policy);
                let hint = match linked == Some(to) {
                    true => say!(in_use_who, who),
                    false => who,
                };
                design::sheet_row(
                    format!("{}/relink/{to}", self.id),
                    policy.name.clone(),
                    self.ladder,
                    self.theme,
                    press(self.editing, move |editing, cx| editing.relink(to, cx)),
                )
                .hint(hint)
                .into_any_element()
            })
            .collect()
    }

    fn transferring(&self, transfer: &Transfer) -> AnyElement {
        let body = match transfer {
            Transfer::Found(_, name) => self.confirming(name),
            Transfer::Asked { problem } => {
                self.finding(problem.clone(), self.shown.sending().then_some(&*WORKING))
            }
            Transfer::Finding { .. } => self.finding(None, Some(&FINDING)),
        };
        self.titled("transfer/head", transfer_title(&self.shown.item))
            .child(body)
            .into_any_element()
    }

    fn confirming(&self, name: &str) -> Stateful<Div> {
        let (id, ladder, theme) = (self.id, self.ladder, self.theme);
        let label = self.shown.item.label.said();
        let said = say!(name_becomes_owner_of_label, name, label);
        let refused = match &self.shown.write {
            Write::Refused(problem) => Some(wrong(
                format!("{id}/transfer/refused"),
                problem.clone(),
                theme,
                ladder,
            )),
            Write::Nothing | Write::Landed | Write::Sent { .. } => None,
        };
        let question = note(said, theme.foreground, ladder).id(format!("{id}/transfer/question"));
        div()
            .id(format!("{id}/transfer/confirm"))
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .p(design::space::BLOCK)
            .child(design::announced(question))
            .children(refused)
            .child(verbs(
                &format!("{id}/transfer"),
                [say!(transfer), &say!(transfer_to_name, name)],
                self.shown.sending().then_some(&*WORKING),
                press(self.editing, Editing::transfer),
                press(self.editing, Editing::close),
                ladder,
                theme,
            ))
    }

    fn finding(&self, problem: Option<String>, busy: Option<&str>) -> Stateful<Div> {
        let (id, ladder, theme) = (self.id, self.ladder, self.theme);
        let submit = self.editing.clone();
        let input = Input::new(self.person(), &self.shown.person, PERSON.to_owned())
            .placeholder(say!(ada_or_12))
            .disabled(busy.is_some());
        let input = match busy {
            Some(_) => input,
            None => input.on_submit(move |_: &(), _, cx| submit.update(cx, Editing::find_owner)),
        };
        div()
            .id(format!("{id}/transfer/find"))
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .p(design::space::BLOCK)
            .child(note(TRANSFER_HELP, theme.muted, ladder))
            .child(
                design::field(input, ladder, theme)
                    .label(PERSON)
                    .when_some(problem, design::Field::problem),
            )
            .child(verbs(
                &format!("{id}/find"),
                [say!(find), say!(find_new_owner)],
                busy,
                press(self.editing, Editing::find_owner),
                press(self.editing, Editing::close),
                ladder,
                theme,
            ))
    }

    fn person(&self) -> String {
        format!("{}/transfer/person", self.id)
    }

    fn titled(&self, head: &str, title: String) -> Div {
        div().flex().flex_col().child(design::sheet_title(
            format!("{}/{head}", self.id),
            title,
            self.ladder,
            self.theme,
        ))
    }

    fn refused(&self) -> Option<Div> {
        let Write::Refused(problem) = &self.shown.write else {
            return None;
        };
        let id = format!("{}/wrong", self.id);
        let said = wrong(id, problem.clone(), self.theme, self.ladder);
        Some(spaced(said))
    }
}

fn wrong(id: String, problem: String, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    design::alerted(note(problem, theme.danger, ladder).id(id))
}

fn spaced(said: impl IntoElement) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(said)
}

fn note(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(text.into())
}

fn line(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    spaced(note(text, tone, ladder))
}

fn verbs(
    base: &str,
    [verb, named]: [&str; 2],
    busy: Option<&str>,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    design::form_verbs(
        design::button(format!("{base}/cancel"), CANCEL, ladder, theme, cancel)
            .kind(ButtonKind::Quiet),
        design::button(
            format!("{base}/submit"),
            verb.to_owned(),
            ladder,
            theme,
            pressed,
        )
        .named(busy.unwrap_or(named).to_owned())
        .kind(ButtonKind::Primary)
        .busy(busy.is_some()),
    )
}
