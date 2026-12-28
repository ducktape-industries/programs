//! One policy read for a page of its own, alike in every view that shows it: its owner and who may
//! write by it, each a link to their page in Members, whether it is still in use, and the items it
//! governs (its own and those of every policy switched into it) a page at a time.
use std::rc::Rc;

use futures::future::try_join_all;
use ownership_contract::{Linked, PageRequest, Party, Policy, PolicyId, Writers};
use view::accounts::Names;
use view::design::Ladder;
use view::host::{Error, Page};
use view::methods::{HostSession, Session};
use view::prelude::*;
use view::{Div, Paged, Stateful, particle};

use crate::called::called;
use crate::kinds::Kind;
use crate::policy_name;
use crate::reads::named;

pub(crate) const OWNER: Words = Words::new("Owner", "소유자");
pub(crate) const POLICY: Words = Words::new("Policy", "정책");
pub(crate) const CAN_EDIT: Words = Words::new("Can edit", "수정할 수 있는 사람");
pub(crate) const STATE: Words = Words::new("State", "상태");
pub(crate) const IN_USE: Words = Words::new("In use", "사용 중");
pub(crate) const RETIRED: Words = Words::new("Retired", "사용 종료");
pub(crate) const UNDER: Words = Words::new("Under this policy", "이 정책이 적용되는 항목");
pub(crate) const NONE_UNDER: Words =
    Words::new("No items are linked to it", "연결된 항목이 없습니다");
pub(crate) const NAMED_ELSEWHERE: Words = Words::new(
    "A program may still name this policy in its own settings, such as an egress route; ownership doesn't list those.",
    "프로그램이 egress 경로 같은 자체 설정에서 이 정책을 사용 중일 수 있습니다. 이런 설정은 ownership 목록에 표시되지 않습니다.",
);
pub(crate) const READING: Words = Words::new("Reading the policy", "정책을 불러오는 중");
pub(crate) const GONE: Words =
    Words::new("No policy has this number.", "이 번호의 정책이 없습니다.");
const ANYONE: Words = Words::new("Anyone", "누구나");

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
    pub names: Names,
    pub sources: Vec<PolicyId>,
}

/// An item the policy governs, its kind where one names it, what it is, the way under its program
/// that opens it where one does, and the policy ownership links it to.
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub through: PolicyId,
    pub linked: Linked,
    pub kind: Option<&'static Kind>,
    pub said: String,
    pub way: Option<Vec<String>>,
}

impl Under {
    pub(crate) fn link(&self, chain: &str) -> Option<String> {
        let way: Vec<&str> = self.way.as_ref()?.iter().map(String::as_str).collect();
        ducklink::mint(chain, &self.linked.program, &way)
    }
}

// The page of one policy, reading what it shows for as long as it is kept.
pub struct PolicyPage {
    shows: Shows,
    read: Reread<Read>,
    items: Option<Paged<Under, PolicyPage>>,
    listed: Vec<PolicyId>,
    // which ids the network runs programs under, by which an item's kind is known
    session: Session,
    _told: Task<()>,
}

impl PolicyPage {
    pub fn open(shows: Shows, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let told = cx.follow::<HostSession>((), |page: &mut Self, session, cx| {
                if let Ok(session) = session {
                    page.is_told(session, cx);
                }
            });
            let mut page = PolicyPage {
                shows,
                read: Reread::default(),
                items: None,
                listed: Vec::new(),
                session: Session::default(),
                _told: told,
            };
            page.reread(cx);
            page
        })
    }

    pub fn title(&self) -> Option<String> {
        let read = self.read.ready()?;
        let policy = read.policy.as_ref()?;
        Some(policy_name(policy, self.reader().as_ref()))
    }

    fn reader(&self) -> Option<Party> {
        self.session.account.map(Party::Account)
    }

    pub fn is_whole(&self) -> bool {
        match &*self.read {
            Loadable::Ready(read) | Loadable::Reloading(read, _) => {
                let lists_items = read
                    .policy
                    .as_ref()
                    .is_some_and(|it| it.switched_to.is_none());
                !lists_items || self.items.as_ref().is_some_and(|items| !items.is_loading())
            }
            Loadable::Failed(_) => true,
            Loadable::Idle | Loadable::Loading(_) => false,
        }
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

    fn is_told(&mut self, session: Session, cx: &mut Context<Self>) {
        let runs_otherwise = session.runs_as != self.session.runs_as;
        self.session = session;
        if runs_otherwise {
            self.items = None;
            self.list_items(cx);
        }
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
        let session = self.session.clone();
        let ask = move |reading: &Reading, after| {
            under(reading.host(), session.clone(), sources.clone(), after)
        };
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
    let named = named(&host, policy.iter().flat_map(parties));
    let sources = async {
        match &policy {
            Some(policy) => sources(&host, policy).await,
            None => Ok(Vec::new()),
        }
    };
    let (names, sources) = futures::try_join!(named, sources)?;
    Ok(Read {
        policy,
        names,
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
    session: Session,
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
        let called = called(&host, session.clone(), &page.items).await?;
        let rows: Vec<Under> = page
            .items
            .into_iter()
            .map(|linked| Under {
                through: policy,
                kind: called.kind(&linked),
                said: called.label(&linked),
                way: called.way(&linked),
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

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn render(
    shown: &Entity<PolicyPage>,
    id: &str,
    chain: &str,
    opened: impl Fn(&mut App) + Clone + 'static,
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
        Loadable::Idle | Loadable::Loading(_) => {
            let id = format!("{id}/reading");
            let policy = design::coming(id, READING, ladder, theme);
            let policy = policy.facts(design::placeholder::ROWS);
            return column.child(policy.build());
        }
    };
    let Some(policy) = &read.policy else {
        return column.child(quiet(GONE, theme));
    };
    let column = column
        .child(facts(
            policy,
            page.reader().as_ref(),
            read,
            (id, chain),
            ladder,
            theme,
        ))
        .child(design::section_head(
            format!("{id}/under"),
            UNDER,
            ladder,
            theme,
        ));
    match policy.switched_to {
        Some(to) => column.child(quiet(
            says!(
                format!("Its items follow #{to} now."),
                format!("이제 이 항목들에는 #{to} 정책이 적용됩니다.")
            ),
            theme,
        )),
        None => {
            let under = (policy.id, &opened);
            column.children(items(shown, &page, under, (id, chain), ladder, theme))
        }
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

fn line(words: impl IntoElement) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(words)
}

fn quiet(text: impl Into<SharedString>, theme: &Theme) -> Div {
    line(design::quiet(text, theme))
}

fn facts(
    policy: &Policy,
    reader: Option<&Party>,
    read: &Read,
    (id, chain): (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let owner = mention(
        format!("{id}/owner/link"),
        &policy.owner,
        None,
        (read, chain),
        ladder,
        theme,
    );
    let name = policy_name(policy, reader);
    let name = caption(format!("{name} · #{}", policy.id), ladder, theme);
    let editors = match editors(policy) {
        None => caption(ANYONE.to_owned(), ladder, theme).into_any_element(),
        Some(parties) if ladder.touch => in_words(
            format!("{id}/editors/named"),
            &parties,
            (read, chain),
            theme,
        )
        .text_type(ladder.caption)
        .into_any_element(),
        Some(parties) => {
            let after = after_each(parties.len());
            let parties = parties.iter().zip(after).map(|(party, after)| {
                let link = format!("{id}/editor/{}", key_of(party));
                mention(link, party, after, (read, chain), ladder, theme)
            });
            let named = div().flex().flex_wrap().items_center().justify_end();
            named
                .gap_x(design::space::XXS)
                .children(parties)
                .into_any_element()
        }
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
    title: Words,
    value: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::row(id, ladder, theme)
        .flex_none()
        .child(design::row_title(title, ladder, theme).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_end()
                .text_right()
                .child(value),
        )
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

fn after_each(count: usize) -> impl Iterator<Item = Option<&'static str>> {
    (0..count).rev().map(|left| match left {
        0 => None,
        1 => Some(says!(" and", ",")),
        _ => Some(","),
    })
}

fn mention(
    id: String,
    party: &Party,
    after: Option<&'static str>,
    (read, chain): (&Read, &str),
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let words = crate::party(party, &read.names);
    let after = after.map(|after| caption(after.to_owned(), ladder, theme));
    match party_link(chain, party) {
        Some(href) => design::link(id, words.clone(), href, ladder, theme)
            .aria_label(words)
            .justify_end()
            .children(after)
            .into_any_element(),
        None => caption(words, ladder, theme)
            .flex()
            .children(after)
            .into_any_element(),
    }
}

fn in_words(
    id: String,
    parties: &[Party],
    (read, chain): (&Read, &str),
    theme: &Theme,
) -> InteractiveText {
    let mut words = String::new();
    let mut names = Vec::new();
    let mut links = Vec::new();
    for (party, after) in parties.iter().zip(after_each(parties.len())) {
        if !words.is_empty() {
            words.push(' ');
        }
        let from = words.len();
        words.push_str(&crate::party(party, &read.names));
        if let Some(link) = party_link(chain, party) {
            names.push(from..words.len());
            links.push(link);
        }
        words.push_str(after.unwrap_or_default());
    }
    InteractiveText::new(id, StyledText::new(words))
        .on_click(names, move |at, _, cx| cx.host().open_link(&links[at]))
        .text_color(theme.muted)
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
            let replaced = says!(
                format!("Replaced by #{to}"),
                format!("{} 대체됨", particle::toward(&format!("#{to}")))
            );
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
    let kept = (under.kind).map_or(under.linked.program.as_str(), |kind| kind.label.said());
    match under.through == shown {
        true => kept.to_owned(),
        false => says!(
            format!("{kept} · from #{}", under.through),
            format!("{kept} · #{}에서 옴", under.through)
        ),
    }
}

fn item(
    under: &Under,
    (policy, opened): (PolicyId, &(impl Fn(&mut App) + Clone + 'static)),
    (id, chain): (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let linked = &under.linked;
    let key = format!("{id}/item/{}/{}", linked.program, hex(&linked.key));
    let row = design::row(key, ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(design::row_words(
            div().truncate().child(under.said.clone()),
        ))
        .child(caption(hint(under, policy), ladder, theme));
    let Some(link) = under.link(chain) else {
        return row;
    };
    let opened = opened.clone();
    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        opened(cx);
        cx.host().open_link(&link);
    };
    design::pressed(row, ladder)
        .role(Role::Link)
        .aria_label(under.said.clone())
        .focusable()
        .on_click(open)
        .child(design::chevron(ladder, theme))
}

fn items(
    shown: &Entity<PolicyPage>,
    page: &PolicyPage,
    (policy, opened): (PolicyId, &(impl Fn(&mut App) + Clone + 'static)),
    (id, chain): (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let is_reading = || {
        let items = design::coming(format!("{id}/items/reading"), READING, ladder, theme);
        let items = items.rows(design::Lead::Icon, design::placeholder::ROWS);
        vec![items.build().into_any_element()]
    };
    let Some(paged) = &page.items else {
        return is_reading();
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
        return is_reading();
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
        .map(|under| item(under, (policy, opened), (id, chain), ladder, theme).into_any_element())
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
    let more = design::show_more(
        paged.further(),
        (&id, says!("items", "항목")),
        ladder,
        theme,
        more,
    );
    shown_rows.extend(more.map(IntoElement::into_any_element));
    shown_rows
}
