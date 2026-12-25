//! One policy read for a page of its own, alike in every view that shows it: its owner and who may
//! write by it, each a link to their page in Members, whether it is still in use, and the items it
//! governs (its own and those of every policy switched into it) a page at a time.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use futures::future::try_join_all;
use ownership_contract::{Linked, PageRequest, Party, Policy, PolicyId, Writers};
use store::KeyCodec;
use view::accounts::Names;
use view::design::Ladder;
use view::host::{Error, Page};
use view::prelude::*;
use view::{Div, Paged, Stateful};

pub(crate) const OWNER: &str = "Owner";
pub(crate) const POLICY: &str = "Policy";
pub(crate) const CAN_EDIT: &str = "Can edit";
pub(crate) const STATE: &str = "State";
pub(crate) const IN_USE: &str = "In use";
pub(crate) const RETIRED: &str = "Retired";
pub(crate) const UNDER: &str = "Under this policy";
pub(crate) const NONE_UNDER: &str = "No items are linked to it";
pub(crate) const NAMED_ELSEWHERE: &str = "A program may still name this policy in its own settings, such as an egress route; ownership doesn't list those.";
pub(crate) const READING: &str = "Reading the policy";
pub(crate) const GONE: &str = "No policy has this number.";
const ANYONE: &str = "Anyone";

// Which policy a page shows: one by its number, or whichever governs an item now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shows {
    // the policy with this number
    Policy(PolicyId),
    // the policy ownership's Effective answers for this item
    Governing { program: String, key: Vec<u8> },
}

// The policy as ownership keeps it, the names of the accounts and groups it names, and the
// policies whose items it governs: itself and each policy switched into it, none once it is
// switched away.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub policy: Option<Policy>,
    pub accounts: Names,
    pub groups: BTreeMap<u64, String>,
    pub sources: Vec<PolicyId>,
}

// An item the policy governs, and the policy ownership links it to.
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub through: PolicyId,
    pub linked: Linked,
}

// The page of one policy, reading what it shows for as long as it is kept.
pub struct PolicyPage {
    shows: Shows,
    read: Reread<Read>,
    items: Option<Paged<Under, PolicyPage>>,
    listed: Vec<PolicyId>,
}

impl PolicyPage {
    pub fn open(shows: Shows, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut page = PolicyPage {
                shows,
                read: Reread::default(),
                items: None,
                listed: Vec::new(),
            };
            page.reread(cx);
            page
        })
    }

    pub fn title(&self) -> Option<String> {
        let read = self.read.ready()?;
        read.policy.as_ref().map(|policy| policy.name.clone())
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        let shows = self.shows.clone();
        cx.reread_then(
            self,
            |page| &mut page.read,
            |_, reading| read(reading.host(), shows),
            |page, cx| page.reread(cx),
            |page, cx| page.list_items(cx),
        );
    }

    fn reread_items(&mut self, cx: &mut Context<Self>) {
        if let Some(items) = &mut self.items {
            items.reread(cx);
        }
    }

    fn list_items(&mut self, cx: &mut Context<Self>) {
        let Some(read) = self.read.ready() else {
            return;
        };
        let listed = self.items.is_some() && self.listed == read.sources;
        if listed {
            return;
        }
        let sources: Rc<[PolicyId]> = read.sources.clone().into();
        self.listed = read.sources.clone();
        let ask = move |reading: &Reading, after| under(reading.host(), sources.clone(), after);
        self.items = Some(Paged::new(ask, |page: &mut Self| page.items.as_mut(), cx));
    }
}

pub async fn read(host: Host, shows: Shows) -> Result<Read, Error> {
    let policy = match shows {
        Shows::Policy(id) => host.query(ownership_contract::ask::Policy { id }).await?,
        Shows::Governing { program, key } => {
            host.query(ownership_contract::ask::Effective { program, key })
                .await?
        }
    };
    let (mut accounts, mut groups) = (BTreeSet::new(), BTreeSet::new());
    for named in policy.iter().flat_map(parties) {
        match named {
            Party::Account(number) => accounts.insert(number),
            Party::Group(group) => groups.insert(group),
            Party::Program(_) | Party::Vote => false,
        };
    }
    let groups = groups.into_iter().map(|group| {
        let asked = host.query(ownership_contract::ask::Group { id: group });
        async move { Ok::<_, Error>(asked.await?.map(|found| (group, found.name))) }
    });
    let sources = async {
        match &policy {
            Some(policy) => sources(&host, policy).await,
            None => Ok(Vec::new()),
        }
    };
    let (accounts, groups, sources) = futures::try_join!(
        view::accounts::named(&host, accounts),
        try_join_all(groups),
        sources,
    )?;
    Ok(Read {
        policy,
        accounts,
        groups: groups.into_iter().flatten().collect(),
        sources,
    })
}

async fn sources(host: &Host, policy: &Policy) -> Result<Vec<PolicyId>, Error> {
    if policy.switched_to.is_some() {
        return Ok(Vec::new());
    }
    let mut sources = vec![policy.id];
    let mut asked = 0;
    while asked < sources.len() {
        let switched = sources[asked..].iter().map(|&into| {
            host.query_all(move |page| ownership_contract::ask::SwitchedInto { policy: into, page })
        });
        let switched = try_join_all(switched).await?;
        asked = sources.len();
        sources.extend(switched.into_iter().flatten());
    }
    Ok(sources)
}

pub fn cursor(source: u64, inner: &[u8]) -> Vec<u8> {
    let mut bytes = source.to_be_bytes().to_vec();
    bytes.extend_from_slice(inner);
    bytes
}

pub fn split(cursor: &[u8]) -> (u64, Option<Vec<u8>>) {
    let (head, inner) = cursor.split_at(cursor.len().min(8));
    let source = <[u8; 8]>::try_from(head).map_or(0, u64::from_be_bytes);
    (source, (!inner.is_empty()).then(|| inner.to_vec()))
}

async fn under(
    host: Host,
    sources: Rc<[PolicyId]>,
    after: Option<Vec<u8>>,
) -> Result<Page<Under>, Error> {
    let (mut source, mut inner) = after.as_deref().map_or((0, None), split);
    loop {
        let at = usize::try_from(source).unwrap_or(usize::MAX);
        let Some(&policy) = sources.get(at) else {
            return Ok((Vec::new(), None));
        };
        let page = host
            .query(ownership_contract::ask::Linked {
                policy,
                page: PageRequest {
                    after: inner.take(),
                    limit: None,
                },
            })
            .await?;
        let rows: Vec<Under> = page
            .items
            .into_iter()
            .map(|linked| Under {
                through: policy,
                linked,
            })
            .collect();
        let last = at + 1 >= sources.len();
        let next = match (page.next, last) {
            (Some(next), _) => Some(cursor(source, &next)),
            (None, false) => Some(cursor(source + 1, &[])),
            (None, true) => None,
        };
        let found = !rows.is_empty();
        match next {
            Some(next) if !found => (source, inner) = split(&next),
            next => return Ok((rows, next)),
        }
    }
}

pub fn parties(policy: &Policy) -> Vec<Party> {
    let mut parties = vec![policy.owner.clone()];
    if let Writers::Listed(listed) = &policy.write {
        parties.extend(
            listed
                .iter()
                .filter(|listed| **listed != policy.owner)
                .cloned(),
        );
    }
    parties
}

pub fn editors(policy: &Policy) -> Option<Vec<Party>> {
    match policy.write {
        Writers::Anyone => None,
        Writers::Owner => Some(vec![policy.owner.clone()]),
        Writers::Listed(_) => Some(parties(policy)),
    }
}

pub fn named(party: &Party, read: &Read) -> String {
    match party {
        Party::Group(group) => read
            .groups
            .get(group)
            .cloned()
            .unwrap_or_else(|| crate::party(party, &read.accounts)),
        Party::Account(_) | Party::Program(_) | Party::Vote => crate::party(party, &read.accounts),
    }
}

pub fn party_link(chain: &str, party: &Party) -> Option<String> {
    match party {
        Party::Account(number) => {
            ducklink::mint(chain, identity_contract::PROGRAM, &[&number.to_string()])
        }
        Party::Group(group) => ducklink::mint(
            chain,
            identity_contract::PROGRAM,
            &["group", &group.to_string()],
        ),
        Party::Program(_) | Party::Vote => None,
    }
}

pub fn policy_link(chain: &str, id: PolicyId) -> Option<String> {
    ducklink::mint(
        chain,
        identity_contract::PROGRAM,
        &["policy", &id.to_string()],
    )
}

pub fn label(key: &[u8]) -> String {
    let mut rest = key;
    let text = String::decode_key(&mut rest).filter(|_| rest.is_empty());
    text.unwrap_or_else(|| hex(key))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn render(
    shown: &Entity<PolicyPage>,
    id: &str,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let page = shown.get();
    let column = div().id(format!("{id}/policy")).flex().flex_col();
    let read = match &*page.read {
        Loadable::Ready(read) | Loadable::Reloading(read, _) => read,
        Loadable::Failed(refusal) => {
            let id = format!("{id}/policy");
            let failed = unread(id, refusal, (shown, PolicyPage::reread), ladder, theme);
            return column.child(failed);
        }
        Loadable::Idle | Loadable::Loading(_) => return column.child(quiet(READING, theme)),
    };
    let Some(policy) = &read.policy else {
        return column.child(quiet(GONE, theme));
    };
    let column = column
        .child(facts(policy, read, id, chain, ladder, theme))
        .child(design::section_head(
            format!("{id}/under"),
            UNDER,
            ladder,
            theme,
        ));
    match policy.switched_to {
        Some(to) => column.child(quiet(format!("Its items follow #{to} now."), theme)),
        None => column.children(items(shown, &page, policy.id, id, ladder, theme)),
    }
}

type Reads = fn(&mut PolicyPage, &mut Context<PolicyPage>);

fn unread(
    id: String,
    refusal: &Error,
    (shown, again): (&Entity<PolicyPage>, Reads),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let shown = shown.clone();
    let retry = move |_: &ClickEvent, _: &mut Window, cx: &mut App| shown.update(cx, again);
    design::refused(&id, design::sentence(refusal), ladder, theme, retry)
}

fn quiet(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(design::quiet(text, theme))
}

fn facts(
    policy: &Policy,
    read: &Read,
    id: &str,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let owner = mention(
        format!("{id}/owner/link"),
        &policy.owner,
        read,
        chain,
        ladder,
        theme,
    );
    let name = caption(format!("{} · #{}", policy.name, policy.id), ladder, theme);
    let editors = match editors(policy) {
        None => caption(ANYONE.to_owned(), ladder, theme).into_any_element(),
        Some(parties) => joined(
            parties
                .iter()
                .map(|party| {
                    let link = format!("{id}/editor/{}", key_of(party));
                    mention(link, party, read, chain, ladder, theme)
                })
                .collect(),
            ladder,
            theme,
        )
        .into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .child(fact(format!("{id}/owner"), OWNER, owner, ladder, theme))
        .child(fact(format!("{id}/name"), POLICY, name, ladder, theme))
        .child(fact(
            format!("{id}/editors"),
            CAN_EDIT,
            editors,
            ladder,
            theme,
        ))
        .child(fact(
            format!("{id}/state"),
            STATE,
            state(policy, id, chain, ladder, theme),
            ladder,
            theme,
        ))
}

fn fact(
    id: String,
    title: &'static str,
    value: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::row(id, ladder, theme)
        .flex_none()
        .child(design::row_words(design::row_title(title, ladder, theme)))
        .child(value)
}

fn caption(text: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text)
}

fn key_of(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account-{number}"),
        Party::Group(group) => format!("group-{group}"),
        Party::Program(program) => format!("program-{program}"),
        Party::Vote => "vote".to_owned(),
    }
}

fn mention(
    id: String,
    party: &Party,
    read: &Read,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let words = named(party, read);
    match party_link(chain, party) {
        Some(href) => design::link(id, words, href, ladder, theme).into_any_element(),
        None => caption(words, ladder, theme).into_any_element(),
    }
}

fn joined(parts: Vec<AnyElement>, ladder: &Ladder, theme: &Theme) -> Div {
    let last = parts.len().saturating_sub(1);
    let mut line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_x(design::space::XXS);
    for (index, part) in parts.into_iter().enumerate() {
        let between = match index {
            0 => None,
            at if at == last => Some(" and "),
            _ => Some(", "),
        };
        if let Some(between) = between {
            line = line.child(caption(between.to_owned(), ladder, theme));
        }
        line = line.child(part);
    }
    line
}

fn state(policy: &Policy, id: &str, chain: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let retired = design::badge(
        format!("{id}/retired"),
        RETIRED,
        ladder,
        theme.muted,
        theme.surface,
    );
    match (policy.retired, policy.switched_to) {
        (_, Some(to)) => {
            let replaced = format!("Replaced by #{to}");
            let link = match policy_link(chain, to) {
                Some(href) => design::link(format!("{id}/replaced"), replaced, href, ladder, theme)
                    .into_any_element(),
                None => caption(replaced, ladder, theme).into_any_element(),
            };
            div()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .child(retired)
                .child(link)
                .into_any_element()
        }
        (true, None) => retired.into_any_element(),
        (false, None) => design::badge(
            format!("{id}/in-use"),
            IN_USE,
            ladder,
            theme.success,
            theme.success_soft,
        )
        .into_any_element(),
    }
}

pub fn hint(under: &Under, shown: PolicyId) -> String {
    match under.through == shown {
        true => under.linked.program.clone(),
        false => format!("{} · from #{}", under.linked.program, under.through),
    }
}

fn items(
    shown: &Entity<PolicyPage>,
    page: &PolicyPage,
    policy: PolicyId,
    id: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(paged) = &page.items else {
        return vec![quiet(READING, theme).into_any_element()];
    };
    let rows = paged.rows();
    if let Some(refusal) = paged.failed() {
        let id = format!("{id}/items");
        return vec![
            unread(
                id,
                refusal,
                (shown, PolicyPage::reread_items),
                ladder,
                theme,
            )
            .into_any_element(),
        ];
    }
    if paged.is_loading() {
        return vec![quiet(READING, theme).into_any_element()];
    }
    if rows.is_empty() {
        let empty = design::empty_state(
            format!("{id}/none"),
            "shield",
            NONE_UNDER,
            NAMED_ELSEWHERE,
            ladder,
            theme,
        );
        return vec![empty.into_any_element()];
    }
    let mut shown_rows: Vec<AnyElement> = rows
        .iter()
        .map(|under| {
            let linked = &under.linked;
            let key = format!("{id}/item/{}/{}", linked.program, hex(&linked.key));
            design::row(key, ladder, theme)
                .min_h(ladder.row_tall)
                .flex_none()
                .child(design::row_words(
                    div().truncate().child(label(&linked.key)),
                ))
                .child(caption(hint(under, policy), ladder, theme))
                .into_any_element()
        })
        .collect();
    let page = shown.clone();
    let more = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        page.update(cx, |page, cx| {
            if let Some(items) = &mut page.items {
                items.more(cx);
            }
        });
    };
    let id = format!("{id}/more");
    let more = design::show_more(paged.further(), (&id, "items"), ladder, theme, more);
    shown_rows.extend(more.map(IntoElement::into_any_element));
    shown_rows
}
