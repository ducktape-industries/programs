//! "Who can edit" on one item a view keeps, alike in every view that links it: whose it is and its
//! policy in words, and for its owner the sheets that relink it to another of their policies and
//! transfer it. Generic over the view through a lens to the slot (`Editing`) the view keeps.
use std::collections::BTreeMap;

use ownership_contract::{Contract as Ownership, Party, Policy, PolicyId, Record, Writers};
use view::design::{Kind as ButtonKind, Ladder, SHEET_INSET};
use view::host::Error;
use view::methods::Change;
use view::prelude::*;
use view::{Div, Stateful};

use crate::page::{self, PolicyPage};
use crate::{Holdings, holdings, party, writers};

// The row's title, and the menu item a view opens its sheet from.
pub const WHO: &str = "Who can edit";
pub(crate) const READING: &str = "Reading who can edit it…";
pub(crate) const BEFORE: &str = "Open (from before policies)";
const POLICIES: &str = "Reading your policies…";
const RELINK_HELP: &str = "Pick the policy that says who may change it beside you.";
const TRANSFER_HELP: &str = "Who should own it: their name or account number.";
const PERSON: &str = "New owner";
const EMPTY: &str = "Type a name or an account number.";
const NOBODY: &str = "No account goes by that.";
const SEVERAL: &str = "Several accounts go by that name: type the number.";
const WORKING: &str = "Working…";
const FINDING: &str = "Finding…";
const CANCEL: &str = "Cancel";

// An item a view keeps: the program and the key ownership records it under, and what a person
// calls it ("#general", "this message").
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub program: String,
    pub key: Vec<u8>,
    pub label: String,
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
    pub names: BTreeMap<u64, String>,
    pub owns: bool,
    pub admits: Option<bool>,
}

// The sheet open over the view: what the item's row says, the owner's policies to relink it to,
// or the transfer (an account found, then a confirm that names it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    About,
    Relink,
    Transfer,
}

// The slot a view keeps per item it shows a row for.
pub struct Editing<V> {
    pub item: Option<Item>,
    // whom `standing` was read for
    pub reader: Option<Party>,
    pub standing: Reread<Standing>,
    pub sheet: Option<Sheet>,
    // the owner's policies, read when Change policy… opens
    pub holdings: Reread<Holdings>,
    pub person: TextField,
    // whom a transfer goes to, found by what was typed, with their name
    pub found: Option<(Party, String)>,
    pub busy: bool,
    pub problem: Option<String>,
    pub page: PolicyPage<V>,
}

impl<V> Default for Editing<V> {
    fn default() -> Self {
        Editing {
            item: None,
            reader: None,
            standing: Reread::default(),
            sheet: None,
            holdings: Reread::default(),
            person: TextField::default(),
            found: None,
            busy: false,
            problem: None,
            page: PolicyPage::default(),
        }
    }
}

pub type Lens<V> = fn(&mut V) -> &mut Editing<V>;

impl<V> Editing<V> {
    // Whether its policy lets the reader change `item`, once read; `None` before then, and for an
    // item with no record.
    pub fn admits(&self, item: &Item) -> Option<bool> {
        let held = self.item.as_ref().is_some_and(|held| held.is(item));
        let standing = self.standing.ready().filter(|_| held)?;
        standing.admits
    }

    pub fn owns(&self) -> bool {
        self.standing.ready().is_some_and(|standing| standing.owns)
    }
}

// `item` is the one the slot shows, for `reader`: read when it is another item or reader than the
// one held, else only its words are kept.
pub fn hold<V: 'static>(
    view: &mut V,
    lens: Lens<V>,
    item: Item,
    reader: Option<Party>,
    cx: &mut Context<V>,
) {
    let editing = lens(view);
    let same = editing.item.as_ref().is_some_and(|held| held.is(&item));
    if same && editing.reader == reader {
        editing.item = Some(item);
        return;
    }
    *editing = Editing {
        item: Some(item),
        reader,
        ..Editing::default()
    };
    reread(view, lens, cx);
}

// Nothing is shown of an item any more: the slot empties.
pub fn let_go<V>(view: &mut V, lens: Lens<V>) {
    let editing = lens(view);
    if editing.item.is_some() {
        *editing = Editing::default();
    }
}

// The held item's standing, read again with what is shown kept.
pub fn reread<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let editing = lens(view);
    let Some(item) = editing.item.clone() else {
        return;
    };
    let reader = editing.reader.clone();
    cx.reread(
        view,
        move |view| &mut lens(view).standing,
        move |_, cx| standing(cx.host(), item, reader),
        move |view, cx| reread(view, lens, cx),
    );
}

// Ownership wrote: the held item is read again where the block touched its record or policy, and
// the owner's policies where the Relink sheet shows them.
/// Follows what an item's policy and its page are read from; `each` hands the change to [`moved`].
pub fn follow<V: 'static>(
    cx: &mut Context<V>,
    each: impl FnMut(&mut V, Result<Option<Change>, Error>, &mut Context<V>) + 'static,
) -> Task<()> {
    let record = ownership_contract::ask::Record {
        program: "".into(),
        key: Vec::new(),
    };
    let effective = ownership_contract::ask::Effective {
        program: "".into(),
        key: Vec::new(),
    };
    let policy = ownership_contract::ask::Policy {
        id: Default::default(),
    };
    let policies = ownership_contract::ask::Policies {
        owner: Party::Vote,
        page: ownership_contract::PageRequest::every(),
    };
    let linked = ownership_contract::ask::Linked {
        policy: Default::default(),
        page: ownership_contract::PageRequest::every(),
    };
    cx.follow_reads::<Ownership>(&[&record, &effective, &policy, &policies, &linked], each)
}

pub fn moved<V: 'static>(
    view: &mut V,
    lens: Lens<V>,
    change: Option<&Change>,
    cx: &mut Context<V>,
) {
    let editing = lens(view);
    let Some(item) = editing.item.clone() else {
        return;
    };
    let relinking = editing.sheet == Some(Sheet::Relink);
    let owner = editing
        .standing
        .ready()
        .and_then(|standing| standing.record.as_ref())
        .map(|record| record.owner.clone());
    let touched = |query: ownership_contract::Query| {
        change.is_none_or(|change| change.touches::<Ownership, _>(&query))
    };
    let record = ownership_contract::Query::Record {
        program: item.program.clone(),
        key: item.key.clone(),
    };
    let effective = ownership_contract::Query::Effective {
        program: item.program,
        key: item.key,
    };
    if touched(record) || touched(effective) {
        reread(view, lens, cx);
    }
    if let Some(owner) = owner.filter(|_| relinking) {
        let policies = ownership_contract::Query::Policies {
            owner,
            page: ownership_contract::PageRequest::every(),
        };
        if touched(policies) {
            read_holdings(view, lens, cx);
        }
    }
    page::moved(view, move |view: &mut V| &mut lens(view).page, change, cx);
}

// What ownership says of `item`, for `reader`.
pub async fn standing(host: Host, item: Item, reader: Option<Party>) -> Result<Standing, Error> {
    let record = host
        .query(ownership_contract::ask::Record {
            program: item.program.clone(),
            key: item.key.clone(),
        })
        .await?;
    let policy = host
        .query(ownership_contract::ask::Effective {
            program: item.program,
            key: item.key,
        })
        .await?;
    let mut numbers = Vec::new();
    if let Some(Record {
        owner: Party::Account(number),
        ..
    }) = &record
    {
        numbers.push(*number);
    }
    if let Some(Policy {
        write: Writers::Listed(parties),
        ..
    }) = &policy
    {
        numbers.extend(parties.iter().filter_map(|party| match party {
            Party::Account(number) => Some(*number),
            Party::Program(_) | Party::Group(_) | Party::Vote => None,
        }));
    }
    let mut names = BTreeMap::new();
    for number in numbers {
        if names.contains_key(&number) {
            continue;
        }
        if let Some(profile) = host
            .query(identity_contract::ask::Profile { number })
            .await?
        {
            names.insert(number, view::design::named(&profile.name, &profile.kind));
        }
    }
    let (owns, admits) = match (&record, &reader) {
        (Some(record), Some(reader)) => {
            let owns = same_ownership_party(&host, &record.owner, reader).await?;
            let admits = match &policy {
                Some(policy) if !owns => policy_allows_reader(&host, policy, reader).await?,
                _ => owns,
            };
            (owns, Some(admits))
        }
        (Some(_), None) => (false, Some(false)),
        (None, _) => (false, None),
    };
    Ok(Standing {
        record,
        policy,
        names,
        owns,
        admits,
    })
}

async fn policy_allows_reader(host: &Host, policy: &Policy, reader: &Party) -> Result<bool, Error> {
    match &policy.write {
        Writers::Anyone => Ok(true),
        Writers::Owner => Ok(false),
        Writers::Listed(parties) => {
            for party in parties {
                if same_ownership_party(host, party, reader).await? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

async fn same_ownership_party(host: &Host, party: &Party, reader: &Party) -> Result<bool, Error> {
    match (party, reader) {
        (party, reader) if party == reader => Ok(true),
        (Party::Program(program), Party::Account(number))
        | (Party::Account(number), Party::Program(program)) => {
            let asked = identity_contract::ask::OfProgram {
                program: program.clone(),
            };
            Ok(host.query(asked).await? == Some(*number))
        }
        _ => Ok(false),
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
    let wanted = typed.to_lowercase();
    let accounts = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let mut matched = accounts
        .into_iter()
        .filter(|account| account.card.name.to_lowercase() == wanted)
        .filter(identity_contract::view::account_listed)
        .filter_map(|account| {
            let party = match account.kind() {
                identity_contract::Kind::System(program) => Party::Program(program),
                identity_contract::Kind::User | identity_contract::Kind::Program { .. } => {
                    Party::Account(account.number)
                }
                identity_contract::Kind::Foreign { .. } => return None,
            };
            Some((party, account.card.name))
        });
    Ok(match (matched.next(), matched.next()) {
        (Some((party, name)), None) => Found::Party(party, name),
        (None, _) => Found::Nobody,
        (Some(_), Some(_)) => Found::Several,
    })
}

pub fn open_sheet<V: 'static>(view: &mut V, lens: Lens<V>, sheet: Sheet, cx: &mut Context<V>) {
    let editing = lens(view);
    if !editing.busy {
        editing.problem = None;
    }
    editing.found = None;
    editing.person.reset("");
    editing.sheet = Some(sheet);
    if sheet == Sheet::Relink {
        read_holdings(view, lens, cx);
    }
    let about = sheet == Sheet::About;
    let governed = governed(lens(view));
    let item = lens(view).item.clone();
    if let Some(item) = item.filter(|_| about && governed) {
        let shows = page::Shows::Governing {
            program: item.program,
            key: item.key,
        };
        page::open(view, move |view: &mut V| &mut lens(view).page, shows, cx);
    }
    cx.notify();
}

// The sheet closes (its Cancel, a dismiss, Back); a write in flight keeps going.
pub fn close_sheet<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let editing = lens(view);
    editing.sheet = None;
    editing.found = None;
    editing.page = PolicyPage::default();
    if !editing.busy {
        editing.problem = None;
    }
    cx.notify();
}

fn read_holdings<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let owner = lens(view)
        .standing
        .ready()
        .and_then(|standing| standing.record.as_ref())
        .map(|record| record.owner.clone());
    let Some(owner) = owner else {
        return;
    };
    cx.reread(
        view,
        move |view| &mut lens(view).holdings,
        move |_, cx| holdings(cx.host(), owner),
        move |view, cx| read_holdings(view, lens, cx),
    );
}

// The held item is linked to the owner's policy `policy`.
pub fn relink<V: 'static>(view: &mut V, lens: Lens<V>, policy: PolicyId, cx: &mut Context<V>) {
    let Some(item) = lens(view).item.clone() else {
        return;
    };
    let op = ownership_contract::Op::Relink {
        program: item.program,
        key: item.key,
        policy,
    };
    send(view, lens, op, cx);
}

// The account typed in the Transfer sheet, found: the sheet asks to confirm it next.
pub fn find_owner<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let editing = lens(view);
    if editing.busy {
        return;
    }
    let typed = editing.person.text().trim().to_owned();
    if typed.is_empty() {
        editing.problem = Some(EMPTY.to_owned());
        cx.notify();
        return;
    }
    editing.busy = true;
    editing.problem = None;
    cx.notify();
    let found = find(cx.host(), typed);
    cx.land(found, move |view, found, cx| {
        let editing = lens(view);
        editing.busy = false;
        match found {
            Ok(Found::Party(party, name)) => editing.found = Some((party, name)),
            Ok(Found::Nobody) => editing.problem = Some(NOBODY.to_owned()),
            Ok(Found::Several) => editing.problem = Some(SEVERAL.to_owned()),
            Err(refusal) => editing.problem = Some(design::sentence(&refusal)),
        }
        cx.notify();
    })
    .detach();
}

// The held item goes to the account its Transfer sheet found.
pub fn transfer<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let editing = lens(view);
    let (Some(item), Some((to, _))) = (editing.item.clone(), editing.found.clone()) else {
        return;
    };
    let op = ownership_contract::Op::Transfer {
        program: item.program,
        key: item.key,
        to,
    };
    send(view, lens, op, cx);
}

fn send<V: 'static>(view: &mut V, lens: Lens<V>, op: ownership_contract::Op, cx: &mut Context<V>) {
    let editing = lens(view);
    if editing.busy {
        return;
    }
    editing.busy = true;
    editing.problem = None;
    let from = editing.sheet;
    cx.notify();
    let ask = cx.host().ask::<Submit<Ownership>>(op);
    cx.land(ask, move |view, result, cx| {
        let problem = design::failure(&result);
        let editing = lens(view);
        editing.busy = false;
        if problem.is_none() && editing.sheet == from {
            editing.sheet = None;
            editing.found = None;
        }
        editing.problem = problem;
        reread(view, lens, cx);
        cx.notify();
    })
    .detach();
}

pub fn row<V: 'static>(
    editing: &Editing<V>,
    id: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    row_titled(editing, id, WHO, lens, cx, ladder, theme)
}

// The row under its own title, for an item whose policy decides something else than an edit
// ("Who can start its conversations").
pub fn row_titled<V: 'static>(
    editing: &Editing<V>,
    id: &str,
    title: &'static str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    editing.item.as_ref()?;
    let row = row_saying(id, title, said(editing), ladder, theme);
    let opens = editing.owns() || governed(editing);
    if !opens {
        return Some(row);
    }
    let press = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        open_sheet(view, lens, Sheet::About, cx)
    });
    Some(
        row.role(Role::Button)
            .focusable()
            .on_click(press)
            .child(design::chevron(ladder, theme)),
    )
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
    design::row(id.to_owned(), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(design::lead(
            design::icon("shield", ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(title, ladder, theme))
                .child(caption(words, ladder, theme)),
        )
}

fn governed<V>(editing: &Editing<V>) -> bool {
    editing
        .standing
        .ready()
        .is_some_and(|standing| standing.policy.is_some())
}

pub(crate) fn said<V>(editing: &Editing<V>) -> String {
    match &*editing.standing {
        Loadable::Ready(standing) | Loadable::Reloading(standing, _) => {
            about(standing, editing.reader.as_ref())
        }
        Loadable::Failed(refusal) => design::sentence(refusal),
        Loadable::Idle | Loadable::Loading(_) => READING.to_owned(),
    }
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
    let owner = match standing.owns {
        true => "You".to_owned(),
        false => party(&record.owner, &standing.names),
    };
    vec![
        format!("Owner: {owner}"),
        format!("Policy: {}", policy.name),
        format!("Can edit: {}", about(standing, reader)),
    ]
}

fn told<V>(editing: &Editing<V>) -> Vec<String> {
    match &*editing.standing {
        Loadable::Ready(standing) | Loadable::Reloading(standing, _) => {
            facts(standing, editing.reader.as_ref())
        }
        _ => vec![said(editing)],
    }
}

fn about_body<V: 'static>(
    editing: &Editing<V>,
    id: &str,
    chain: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    if editing.page.shows.is_some() {
        let page = page::render(
            &editing.page,
            id,
            chain,
            move |view: &mut V| &mut lens(view).page,
            cx,
            ladder,
            theme,
        );
        return page.into_any_element();
    }
    div()
        .id(format!("{id}/about"))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(SHEET_INSET)
        .py(design::space::LG)
        .children(
            told(editing)
                .into_iter()
                .map(|line| note(line, theme.foreground, ladder)),
        )
        .into_any_element()
}

fn caption(text: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text)
}

fn title(sheet: Sheet, item: &Item) -> String {
    match sheet {
        Sheet::About => format!("{WHO} {}", item.label),
        Sheet::Relink => format!("Change the policy of {}", item.label),
        Sheet::Transfer => format!("Transfer {}", item.label),
    }
}

// The sheet open over the view, if one is: `id` leads every id in it.
pub fn sheet<V: 'static>(
    editing: &Editing<V>,
    id: &str,
    chain: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = editing.sheet?;
    let item = editing.item.as_ref()?;
    let (shown, body) = match (open, editing.standing.ready()) {
        (Sheet::Relink, Some(_)) => (open, relinking(editing, item, id, lens, cx, ladder, theme)),
        (Sheet::Transfer, Some(_)) => (
            open,
            transferring(editing, item, id, lens, cx, ladder, theme),
        ),
        _ => (
            Sheet::About,
            about_sheet(editing, id, chain, lens, cx, ladder, theme),
        ),
    };
    let close = cx.listener(move |view: &mut V, _: &(), _, cx| close_sheet(view, lens, cx));
    let sheet = design::sheet(format!("{id}/sheet"), title(shown, item), ladder, theme)
        .on_dismiss(close)
        .child(body);
    Some(sheet.into_any_element())
}

fn about_sheet<V: 'static>(
    editing: &Editing<V>,
    id: &str,
    chain: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let to = |sheet: Sheet| {
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| open_sheet(view, lens, sheet, cx))
    };
    let relink = design::sheet_row(
        format!("{id}/relink"),
        "Change policy…",
        ladder,
        theme,
        to(Sheet::Relink),
    )
    .icon("shield");
    let transfer = design::sheet_row(
        format!("{id}/transfer"),
        "Transfer…",
        ladder,
        theme,
        to(Sheet::Transfer),
    )
    .icon("send");
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            format!("{id}/head"),
            editing
                .item
                .as_ref()
                .map(|item| title(Sheet::About, item))
                .unwrap_or_default(),
            ladder,
            theme,
        ))
        .child(about_body(editing, id, chain, lens, cx, ladder, theme))
        .when(editing.owns(), |column| {
            column.child(relink).child(transfer)
        })
        .into_any_element()
}

fn relinking<V: 'static>(
    editing: &Editing<V>,
    item: &Item,
    id: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let linked = editing
        .standing
        .ready()
        .and_then(|standing| standing.record.as_ref())
        .map(|record| record.policy);
    let rows: Vec<AnyElement> = match &*editing.holdings {
        Loadable::Ready(holdings) | Loadable::Reloading(holdings, _) => {
            relink_rows(holdings, linked, id, lens, cx, ladder, theme)
        }
        Loadable::Failed(refusal) => {
            vec![line(design::sentence(refusal), theme.danger, ladder).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            vec![line(POLICIES, theme.muted, ladder).into_any_element()]
        }
    };
    let busy = editing.busy.then(|| line(WORKING, theme.muted, ladder));
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            format!("{id}/relink/head"),
            title(Sheet::Relink, item),
            ladder,
            theme,
        ))
        .child(line(RELINK_HELP, theme.muted, ladder))
        .children(rows)
        .children(busy)
        .children(refused(editing, ladder, theme))
        .into_any_element()
}

fn relink_rows<V: 'static>(
    holdings: &Holdings,
    linked: Option<PolicyId>,
    id: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    holdings
        .live()
        .map(|policy| {
            let to = policy.id;
            let press =
                cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| relink(view, lens, to, cx));
            let who = holdings.writers(policy);
            let hint = match linked == Some(to) {
                true => format!("In use · {who}"),
                false => who,
            };
            design::sheet_row(
                format!("{id}/relink/{to}"),
                policy.name.clone(),
                ladder,
                theme,
                press,
            )
            .hint(hint)
            .into_any_element()
        })
        .collect()
}

fn transferring<V: 'static>(
    editing: &Editing<V>,
    item: &Item,
    id: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let busy = editing.busy;
    let cancel =
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| close_sheet(view, lens, cx));
    let body = match &editing.found {
        Some((_, name)) => {
            let confirm =
                cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| transfer(view, lens, cx));
            let said = format!(
                "{name} becomes the owner of {}. You can't take it back: only {name} can give it \
                 back to you.",
                item.label
            );
            div()
                .id(format!("{id}/transfer/confirm"))
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(SHEET_INSET)
                .child(note(said, theme.foreground, ladder))
                .children(
                    editing
                        .problem
                        .clone()
                        .map(|problem| note(problem, theme.danger, ladder)),
                )
                .child(verbs(
                    &format!("{id}/transfer"),
                    "Transfer",
                    busy.then_some(WORKING),
                    confirm,
                    cancel,
                    ladder,
                    theme,
                ))
        }
        None => {
            let input = Input::new(
                format!("{id}/transfer/person"),
                &editing.person,
                PERSON.to_owned(),
            )
            .placeholder("Ada or #12")
            .disabled(busy);
            let input = match busy {
                true => input,
                false => input.on_submit(
                    cx.listener(move |view: &mut V, _: &(), _, cx| find_owner(view, lens, cx)),
                ),
            };
            let find =
                cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| find_owner(view, lens, cx));
            div()
                .id(format!("{id}/transfer/find"))
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(SHEET_INSET)
                .child(note(TRANSFER_HELP, theme.muted, ladder))
                .child(
                    design::field(input, ladder, theme)
                        .label(PERSON)
                        .when_some(editing.problem.clone(), design::Field::problem),
                )
                .child(verbs(
                    &format!("{id}/find"),
                    "Find",
                    busy.then_some(FINDING),
                    find,
                    cancel,
                    ladder,
                    theme,
                ))
        }
    };
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            format!("{id}/transfer/head"),
            title(Sheet::Transfer, item),
            ladder,
            theme,
        ))
        .child(body)
        .into_any_element()
}

fn note(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(text.into())
}

fn line(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .px(SHEET_INSET)
        .py(design::space::SM)
        .child(note(text, tone, ladder))
}

fn refused<V>(editing: &Editing<V>, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let said = editing.problem.clone()?;
    Some(line(said, theme.danger, ladder))
}

fn verbs(
    base: &str,
    verb: &str,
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
        .kind(ButtonKind::Primary)
        .busy(busy.is_some()),
    )
}
