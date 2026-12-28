//! "Who can edit" on one item a view keeps, alike in every view that links it: whose it is and its
//! policy in words, and for its owner the sheets that relink it to another of their policies and
//! transfer it. An item is an entity (`Editing`) its view keeps through a `Held`.
use std::cell::Ref;

use identity_contract::name;
use ownership_contract::{Contract as Ownership, PageRequest, Party, Policy, PolicyId, Record};
use view::accounts::Names;
use view::design::{Kind as ButtonKind, Ladder};
use view::host::Error;
use view::prelude::*;
use view::{AppContext, Div, Stateful, particle};

use crate::page::{self, PolicyPage};
use crate::reads::named;
use crate::{Holdings, holdings, party, policy_name, writers};

// The row's title, and the menu item a view opens its sheet from.
pub const WHO: Words = Words::new("Who can edit", "수정할 수 있는 사람");
pub(crate) const READING: Words = Words::new("Reading who can edit it", "수정 권한을 불러오는 중");
pub(crate) const BEFORE: Words = Words::new("Anyone (no policy yet)", "누구나 (아직 정책 없음)");
const POLICIES: Words = Words::new("Reading your policies", "내 정책을 불러오는 중");
const RELINK_HELP: Words = Words::new(
    "Pick the policy that says who may change it besides you.",
    "나 외에 누가 수정할 수 있는지 정하는 정책을 고르세요.",
);
const TRANSFER_HELP: Words = Words::new(
    "Who should own it: their name or account number.",
    "새 소유자의 이름이나 계정 번호를 적으세요.",
);
const PERSON: Words = Words::new("New owner", "새 소유자");
const EMPTY: Words = Words::new(
    "Type a name or an account number.",
    "이름이나 계정 번호를 적으세요.",
);
const NOBODY: Words = Words::new("No account goes by that.", "일치하는 계정이 없습니다.");
const SEVERAL: Words = Words::new(
    "Several accounts go by that name: type the number.",
    "같은 이름의 계정이 여러 개입니다. 계정 번호를 입력하세요.",
);
const WORKING: Words = Words::new("Working…", "처리 중…");
const FINDING: Words = Words::new("Finding…", "찾는 중…");
const CANCEL: Words = Words::new("Cancel", "취소");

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
        Tongue::English.saying(|| self.said().to_owned())
    }
}

impl Item {
    fn is(&self, other: &Item) -> bool {
        self.program == other.program && self.key == other.key
    }
}

// What ownership says of an item, read whole: its record and the policy that governs it (none for
// an item from before policies), the names of the accounts they name, whether the reader owns it,
// and whether its policy lets them change it (`None` with no record: the view keeps the rule it
// had before policies).
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub record: Option<Record>,
    pub policy: Option<Policy>,
    pub names: Names,
    pub owns: bool,
    pub admits: Option<bool>,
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

// The sheet open on the item: what its row says (with the governing policy's page, once one
// governs it), the owner's policies to relink it to, or the transfer.
enum Open {
    Nothing,
    About(About),
    Relink,
    Transfer(Transfer),
}

/// What the row says, in a sheet that stands once the governing policy's page is whole, or at once.
struct About {
    page: Option<Entity<PolicyPage>>,
    page_is_whole: bool,
    at_once: bool,
}

impl About {
    fn reads_its_page(&self) -> bool {
        self.page.is_some() && !self.page_is_whole
    }

    fn stands(&self) -> bool {
        self.at_once || !self.reads_its_page()
    }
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
        (self.shown.as_ref()).is_some_and(|shown| match &shown.get().open {
            Open::Nothing => false,
            Open::About(about) => about.stands(),
            Open::Relink | Open::Transfer(_) => true,
        })
    }

    // The sheet over the row, for an item whose row is not drawn: opened from a menu.
    pub fn open_sheet<C: AppContext>(&self, cx: &mut C) {
        if let Some(shown) = &self.shown {
            shown.update(cx, |shown, cx| shown.open_about(true, cx));
        }
    }

    // The sheet closes (its Cancel, a dismiss, Back) and a write in flight keeps going; whether
    // one was open.
    pub fn close_sheet<C: AppContext>(&self, cx: &mut C) -> bool {
        let is_open = self.sheet_is_open();
        let opened = |shown: &&Entity<Editing>| !matches!(shown.get().open, Open::Nothing);
        if let Some(shown) = self.shown.as_ref().filter(opened) {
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
        let words = match shown.said() {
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
        let comes = shown.sheet_comes();
        let opens = match comes {
            true => design::spinner(format!("{id}/reading"), READING, theme).into_any_element(),
            false => design::chevron(ladder, theme).into_any_element(),
        };
        Some(
            row.role(Role::Button)
                .focusable()
                .aria_busy(comes)
                .on_click(press(editing, Editing::press_row))
                .child(opens),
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
        let (title, body) = match &shown.open {
            Open::Nothing => return None,
            Open::Relink if read => (relink_title(&shown.item), drawn.relinking()),
            Open::Transfer(transfer) if read => {
                (transfer_title(&shown.item), drawn.transferring(transfer))
            }
            Open::About(about) if !about.stands() => return None,
            Open::About(_) | Open::Relink | Open::Transfer(_) => {
                (about_title(&shown.item), drawn.about())
            }
        };
        let close = editing.clone();
        let sheet = design::sheet(format!("{id}/sheet"), title, ladder, theme)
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
            |editing, cx| {
                editing.give_way(cx);
                editing.show_page(cx);
            },
        );
    }

    // An item handed over while its owner's sheets stood open is no longer theirs to change: the
    // sheet says whose it is now. The answer to a write still out closes or keeps its own sheet.
    fn give_way(&mut self, cx: &mut Context<Self>) {
        let changes_it = matches!(self.open, Open::Relink | Open::Transfer(_));
        let handed_over = (self.standing.ready()).is_some_and(|standing| !standing.owns);
        let gives_way = changes_it && handed_over && !self.sending();
        if gives_way {
            self.open_about(true, cx);
        }
    }

    fn owns(&self) -> bool {
        (self.standing.ready()).is_some_and(|standing| standing.owns)
    }

    fn governed(&self) -> bool {
        (self.standing.ready()).is_some_and(|standing| standing.policy.is_some())
    }

    fn sending(&self) -> bool {
        matches!(self.write, Write::Sent { .. })
    }

    fn sheet_comes(&self) -> bool {
        matches!(&self.open, Open::About(about) if !about.stands())
    }

    fn press_row(&mut self, cx: &mut Context<Self>) {
        if !self.sheet_comes() {
            self.open_about(false, cx);
        }
    }

    fn open_about(&mut self, at_once: bool, cx: &mut Context<Self>) {
        self.open = Open::About(About {
            page: self.governed().then(|| self.page(cx)),
            page_is_whole: false,
            at_once,
        });
        cx.notify();
    }

    fn show_page(&mut self, cx: &mut Context<Self>) {
        let has_none = matches!(&self.open, Open::About(about) if about.page.is_none());
        let is_governed_since = has_none && self.governed();
        if is_governed_since {
            self.open_about(true, cx);
        }
    }

    fn page(&self, cx: &mut Context<Self>) -> Entity<PolicyPage> {
        let shows = page::Shows::Governing {
            program: self.item.program.clone(),
            key: self.item.key.clone(),
        };
        let page = PolicyPage::open(shows, cx);
        cx.observe(&page, Self::page_moved).detach();
        page
    }

    fn page_moved(&mut self, page: Entity<PolicyPage>, cx: &mut Context<Self>) {
        let Open::About(about) = &mut self.open else {
            return;
        };
        let is_whole_now =
            about.reads_its_page() && about.page.as_ref() == Some(&page) && page.get().is_whole();
        if is_whole_now {
            about.page_is_whole = true;
            cx.notify();
        }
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
        let record = self.standing.ready().and_then(|read| read.record.as_ref());
        let Some(owner) = record.map(|record| record.owner.clone()) else {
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
        let record = self.standing.ready().and_then(|read| read.record.as_ref());
        if record.is_some_and(|record| record.policy == policy) {
            return self.close(cx);
        }
        let op = ownership_contract::Op::Relink {
            program: self.item.program.clone(),
            key: self.item.key.clone(),
            policy,
        };
        self.send(op, cx);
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
                let found = find(cx.host(), typed);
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
        let op = ownership_contract::Op::Transfer {
            program: self.item.program.clone(),
            key: self.item.key.clone(),
            to: to.clone(),
        };
        self.send(op, cx);
    }

    fn send(&mut self, op: ownership_contract::Op, cx: &mut Context<Self>) {
        if self.sending() {
            return;
        }
        let ask = cx.host().ask::<Submit<Ownership>>(op);
        let answer = cx.land(ask, |editing, answer, cx| {
            editing.write = match design::failure(&answer) {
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

    fn said(&self) -> Option<String> {
        match &*self.standing {
            Loadable::Ready(standing) | Loadable::Reloading(standing, _) => {
                Some(about(standing, self.reader.as_ref()))
            }
            Loadable::Failed(refusal) => Some(design::sentence(refusal)),
            Loadable::Idle | Loadable::Loading(_) => None,
        }
    }

    fn told(&self) -> Option<Vec<String>> {
        let standing = self.standing.ready()?;
        Some(facts(standing, self.reader.as_ref()))
    }
}

// What ownership says of `item`, for `reader`.
pub async fn standing(host: Host, item: Item, reader: Option<Party>) -> Result<Standing, Error> {
    let record = host.query(ownership_contract::ask::Record {
        program: item.program.clone(),
        key: item.key.clone(),
    });
    let policy = host.query(ownership_contract::ask::Effective {
        program: item.program,
        key: item.key,
    });
    let (record, policy) = futures::try_join!(record, policy)?;
    let owner = record.iter().map(|record| record.owner.clone());
    let names = named(&host, owner.chain(policy.iter().flat_map(page::parties)));
    let judged = async {
        match (&record, &reader) {
            (Some(record), Some(reader)) => {
                judged(&host, &record.owner, policy.as_ref(), reader).await
            }
            (Some(_), None) => Ok((false, Some(false))),
            (None, _) => Ok((false, None)),
        }
    };
    let (names, (owns, admits)) = futures::try_join!(names, judged)?;
    Ok(Standing {
        record,
        policy,
        names,
        owns,
        admits,
    })
}

// Whether `reader` acts for the item's `owner`, and whether they may change the item: its owner
// always may, and ownership's own `Admits` says of everyone else.
async fn judged(
    host: &Host,
    owner: &Party,
    policy: Option<&Policy>,
    reader: &Party,
) -> Result<(bool, Option<bool>), Error> {
    if owner == reader {
        return Ok((true, Some(true)));
    }
    let Some(account) = acting_account(host, reader).await? else {
        return Ok((false, Some(false)));
    };
    if acts_for(host, owner, account).await? {
        return Ok((true, Some(true)));
    }
    let admits = match policy {
        Some(policy) => {
            let asked = ownership_contract::ask::Admits {
                policy: policy.id,
                account,
            };
            host.query(asked).await?
        }
        None => false,
    };
    Ok((false, Some(admits)))
}

async fn acting_account(host: &Host, party: &Party) -> Result<Option<u64>, Error> {
    match party {
        Party::Account(number) => Ok(Some(*number)),
        Party::Program(program) => {
            let asked = identity_contract::ask::OfProgram {
                program: program.clone(),
            };
            host.query(asked).await
        }
        Party::Group(_) | Party::Vote => Ok(None),
    }
}

async fn acts_for(host: &Host, party: &Party, account: u64) -> Result<bool, Error> {
    match party {
        Party::Group(group) => {
            let asked = ownership_contract::ask::InGroup {
                group: *group,
                account,
            };
            host.query(asked).await
        }
        Party::Account(_) | Party::Program(_) | Party::Vote => {
            Ok(acting_account(host, party).await? == Some(account))
        }
    }
}

// A party a person typed, by name or number, with the name it goes by.
pub enum Found {
    Party(Party, String),
    Nobody,
    Several,
}

// The account (or program) `typed` names: `#12` or `12` by number, else every account whose name
// is it, letter case aside.
pub async fn find(host: Host, typed: String) -> Result<Found, Error> {
    let numbered = typed.strip_prefix('#').unwrap_or(&typed).parse::<u64>();
    if let Ok(number) = numbered {
        return Ok(
            match host
                .query(identity_contract::ask::Profile { number })
                .await?
            {
                Some(profile) => Found::Party(Party::Account(number), profile.name),
                None => Found::Nobody,
            },
        );
    }
    let wanted = name::key(&typed);
    let starting = host
        .query(identity_contract::ask::Named {
            starts: typed,
            programs: true,
            page: PageRequest::first(::store::LISTED),
        })
        .await?;
    let mut matched = starting
        .items
        .iter()
        .filter_map(|face| face.read())
        .filter(|face| name::key(&face.name) == wanted)
        .filter_map(|face| {
            let party = match face.kind {
                identity_contract::Kind::System(program) => Party::Program(program),
                identity_contract::Kind::User | identity_contract::Kind::Program { .. } => {
                    Party::Account(face.number)
                }
                identity_contract::Kind::Foreign { .. } => return None,
            };
            Some((party, face.name))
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
    let (Some(record), Some(policy)) = (&standing.record, &standing.policy) else {
        return BEFORE.to_owned();
    };
    writers(&policy.write, &record.owner, reader, &standing.names)
}

pub(crate) fn facts(standing: &Standing, reader: Option<&Party>) -> Vec<String> {
    let (Some(record), Some(policy)) = (&standing.record, &standing.policy) else {
        return vec![BEFORE.to_owned()];
    };
    let owner = match (&record.owner, standing.owns) {
        (Party::Group(_), _) | (_, false) => party(&record.owner, &standing.names),
        (_, true) => says!("You", "나").to_owned(),
    };
    let named = policy_name(policy, reader);
    vec![
        says!(format!("Owner: {owner}"), format!("소유자: {owner}")),
        says!(format!("Policy: {named}"), format!("정책: {named}")),
        says!(
            format!("Can edit: {}", about(standing, reader)),
            format!("수정할 수 있는 사람: {}", about(standing, reader))
        ),
    ]
}

fn caption(text: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text)
}

fn to_come(id: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let width = design::placeholder::CAPTION * 0.6;
    let line = design::placeholder::line(ladder.caption, width, theme.surface_raised);
    design::placeholder::region(id, READING, div().child(line))
}

fn about_title(item: &Item) -> String {
    says!(
        format!("{WHO} {}", item.label.said()),
        format!("{}: {WHO}", item.label.said())
    )
}

fn relink_title(item: &Item) -> String {
    says!(
        format!("Change the policy of {}", item.label.said()),
        format!("{}의 정책 바꾸기", item.label.said())
    )
}

fn transfer_title(item: &Item) -> String {
    says!(
        format!("Transfer {}", item.label.said()),
        format!("{} 소유권 이전", item.label.said())
    )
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
        let about = match &self.shown.open {
            Open::About(about) => Some(about),
            Open::Nothing | Open::Relink | Open::Transfer(_) => None,
        };
        let reads_its_page = about.is_some_and(About::reads_its_page);
        let page = about.filter(|_| !reads_its_page);
        let page = page.and_then(|about| about.page.as_ref());
        let told = self.shown.told().filter(|_| !reads_its_page);
        let about = format!("{id}/about");
        let body = match (page, self.shown.standing.failed(), told) {
            (Some(page), ..) => {
                let sheet = self.editing.clone();
                let leaves = move |cx: &mut App| sheet.update(cx, Editing::close);
                page::render(page, id, self.chain, leaves, ladder, theme).into_any_element()
            }
            (None, Some(refusal), _) => {
                let retry = press(self.editing, Editing::read);
                let why = design::sentence(refusal);
                design::refused(&about, why, ladder, theme, retry).into_any_element()
            }
            (None, None, None) => {
                let policy = design::coming(about, READING, ladder, theme);
                let policy = policy.facts(design::placeholder::ROWS);
                policy.build().into_any_element()
            }
            (None, None, Some(told)) => div()
                .id(about)
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .px(design::space::BLOCK)
                .py(design::space::LG)
                .children((told.into_iter()).map(|line| note(line, theme.foreground, ladder)))
                .into_any_element(),
        };
        let changes_it = self.shown.owns() && !reads_its_page;
        let owner = changes_it.then(|| {
            let relink = design::sheet_row(
                format!("{id}/relink"),
                says!("Change policy…", "정책 바꾸기…"),
                ladder,
                theme,
                press(self.editing, Editing::open_relink),
            )
            .icon("shield");
            let (editing, person) = (self.editing.clone(), self.person());
            let transfer = design::sheet_row(
                format!("{id}/transfer"),
                says!("Transfer…", "소유권 이전…"),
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
        let record = (self.shown.standing.ready()).and_then(|read| read.record.as_ref());
        let linked = record.map(|record| record.policy);
        holdings
            .live()
            .map(|policy| {
                let to = policy.id;
                let who = holdings.writers(policy);
                let hint = match linked == Some(to) {
                    true => says!(format!("In use · {who}"), format!("사용 중 · {who}")),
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
        let said = says!(
            format!(
                "{name} becomes the owner of {label}. You can't take it back: only {name} can give it back to you."
            ),
            format!(
                "{label} 소유자가 {} 바뀝니다. 직접 되돌릴 수는 없고, {name}만 다시 넘겨줄 수 있습니다.",
                particle::toward(name)
            )
        );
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
                [
                    says!("Transfer", "소유권 이전"),
                    &says!(
                        format!("Transfer to {name}"),
                        format!("{name}에게 소유권 이전")
                    ),
                ],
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
            .placeholder(says!("Ada or #12", "Ada 또는 #12"))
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
                [
                    says!("Find", "찾기"),
                    says!("Find the new owner", "새 소유자 찾기"),
                ],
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
            busy.unwrap_or(verb),
            ladder,
            theme,
            pressed,
        )
        .named(busy.unwrap_or(named).to_owned())
        .kind(ButtonKind::Primary)
        .busy(busy.is_some()),
    )
}
