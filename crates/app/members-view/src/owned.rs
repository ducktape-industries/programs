//! What Members shows of the ownership program, for both trees: the policies an account or a
//! group owns, a group's manager and members, and one policy's page, each listing read a page at
//! a time as far as Show more reaches.
use ownership_contract::{Group, PageRequest, Party, Policy, PolicyId, Writers, ask};
use policy_view::page::{self, PolicyPage};
use view::design::{self, Further, Ladder, Lead, placeholder, space};
use view::prelude::*;
use view::{Div, Paged, Reading, Stateful};

use crate::ui::phone::over_the_roster;
use crate::{Members, Page, name_or_number, spoken, words};

pub(crate) struct Policies {
    listed: Paged<Policy, Policies>,
}

fn listed(policies: &mut Policies) -> Option<&mut Paged<Policy, Policies>> {
    Some(&mut policies.listed)
}

impl Policies {
    pub(crate) fn of(owner: Party, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self {
            listed: Paged::new(
                move |reading, after| {
                    let reply = reading.host().query(ask::Policies {
                        owner: owner.clone(),
                        page: PageRequest { after, limit: None },
                    });
                    async move { reply.await.map(|page| (page.items, page.next)) }
                },
                listed,
                cx,
            ),
        })
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        self.listed.reread(cx);
    }

    pub(crate) fn rest(&mut self) {
        self.listed.rest();
    }

    pub(crate) fn is_read(&self) -> bool {
        !self.listed.is_loading()
    }
}

pub(crate) struct OpenGroup {
    id: u64,
    group: Reread<Option<Group>>,
    members: Paged<u64, OpenGroup>,
    policies: Entity<Policies>,
}

fn members(group: &mut OpenGroup) -> Option<&mut Paged<u64, OpenGroup>> {
    Some(&mut group.members)
}

impl OpenGroup {
    fn open(id: u64, cx: &mut Context<Self>) -> Self {
        let ask_members = move |reading: &Reading, after| {
            let reply = reading.host().query(ask::Members {
                group: id,
                page: PageRequest { after, limit: None },
            });
            async move { reply.await.map(|page| (page.items, page.next)) }
        };
        let mut open = Self {
            id,
            group: Reread::default(),
            members: Paged::new(ask_members, members, cx),
            policies: Policies::of(Party::Group(id), cx),
        };
        open.read_group(cx);
        open
    }

    pub(crate) fn has_what_it_opens_with(&self) -> bool {
        let lists_are_read = !self.members.is_loading() & self.policies.get().is_read();
        crate::member::is_read(&self.group) & lists_are_read
    }

    fn read_group(&mut self, cx: &mut Context<Self>) {
        self.group = Reread::default();
        let asked = ask::Group { id: self.id };
        cx.stand(
            self,
            |open| &mut open.group,
            asked,
            |group| group,
            |_, _| {},
        );
    }

    fn read_members(&mut self, cx: &mut Context<Self>) {
        self.members.reread(cx);
    }
}

// The page of the ownership program on top, made anew as it comes on top.
#[derive(Default)]
pub(crate) enum Owned {
    #[default]
    Nothing,
    Group(Entity<OpenGroup>),
    Policy(PolicyId, Entity<PolicyPage>),
}

impl Owned {
    pub(crate) fn open(top: Page, cx: &mut App) -> Self {
        match top {
            Page::Roster | Page::Member(_) => Owned::Nothing,
            Page::Group(id) => Owned::Group(cx.new(|cx| OpenGroup::open(id, cx))),
            Page::Policy(id) => Owned::Policy(id, PolicyPage::open(page::Shows::Policy(id), cx)),
        }
    }
}

// What stands in place of a listing's rows while none is held.
fn instead<T: 'static, V: 'static>(
    id: &'static str,
    listing: &Paged<T, V>,
    (is_reading, lead): (&'static str, Lead),
    retry: (&Entity<V>, crate::Reads<V>),
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    match listing.failed() {
        Some(refusal) => Some(crate::again(id, refusal, retry, ladder, theme).into_any_element()),
        None => (listing.is_loading()).then(|| {
            let rows = design::coming(id, is_reading, ladder, theme);
            rows.rows(lead, placeholder::ROWS)
                .build()
                .into_any_element()
        }),
    }
}

fn count<T: 'static, V: 'static>(listing: &Paged<T, V>) -> String {
    let more = if listing.goes_on() { "+" } else { "" };
    format!("{}{more}", listing.rows().len())
}

pub(crate) fn more<V: 'static, T: PartialEq + Clone + 'static>(
    names: (&'static str, &str),
    further: Further<'_>,
    listing: &Entity<V>,
    slot: fn(&mut V) -> Option<&mut Paged<T, V>>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let listing = listing.clone();
    let press = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        listing.update(cx, |view, cx| {
            if let Some(paged) = slot(view) {
                paged.more(cx);
            }
        });
    };
    let more = design::show_more(further, names, ladder, theme, press);
    more.map(IntoElement::into_any_element)
}

fn quiet(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .px(space::BLOCK)
        .py(space::SM)
        .child(design::quiet(text, theme))
        .into_any_element()
}

pub(crate) fn policy_rows(
    view: &Members,
    policies: &Entity<Policies>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let read = policies.get();
    let id = "members-policies-reading";
    if let Some(instead) = instead(
        id,
        &read.listed,
        (say!(reading_its_policies), Lead::Icon),
        (policies, Policies::ask),
        ladder,
        theme,
    ) {
        return (String::new(), vec![instead]);
    }
    if read.listed.rows().is_empty() {
        return (
            "0".to_owned(),
            vec![quiet("members-no-policies", say!(owns_no_policies), theme)],
        );
    }
    let reader = view.me.map(Party::Account);
    let owned = read.listed.rows().iter();
    let mut rows: Vec<AnyElement> = owned
        .map(|policy| policy_row(policy, view, reader.as_ref(), cx, ladder, theme))
        .collect();
    rows.extend(more(
        ("members-policies-more", say!(policies_in_text)),
        read.listed.further(),
        policies,
        listed,
        ladder,
        theme,
    ));
    (count(&read.listed), rows)
}

fn policy_row(
    policy: &Policy,
    view: &Members,
    reader: Option<&Party>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id: PolicyId = policy.id;
    let writers = policy_view::writers(&policy.write, &policy.owner, reader, view.names());
    let named: Vec<String> = match policy.write {
        Writers::Anyone => Vec::new(),
        Writers::Owner | Writers::Listed(_) => page::parties(policy)
            .iter()
            .filter(|party| Some(*party) != reader)
            .map(|party| policy_view::party(party, view.names()))
            .collect(),
    };
    let retired = policy.retired.then(|| {
        design::badge(
            format!("members-policy-{id}-retired"),
            say!(retired),
            ladder,
            theme.muted,
            theme.surface,
        )
    });
    let name = policy_view::policy_name(policy, reader);
    let words = design::row_words(design::one_line(div(), ladder).child(name.clone()));
    let row = design::row(format!("members-policy-{id}"), ladder, theme);
    design::pressed(row, ladder)
        .when_some(view.link_to(Page::Policy(id)), |row, address| {
            row.resource(address)
        })
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(name)
        .aria_description(writers.clone())
        .focusable()
        .on_click(
            cx.listener(move |view, _: &ClickEvent, _, cx| view.open_page(Page::Policy(id), cx)),
        )
        .child(design::lead(
            design::icon("shield", ladder.icon_row).text_color(theme.muted),
        ))
        .child(words.child(view.accounts.once_named(
            design::row_caption(writers, ladder, theme),
            named.iter().map(String::as_str),
        )))
        .children(retired)
        .child(design::chevron(ladder, theme))
        .into_any_element()
}

fn section(
    id: &'static str,
    title: &'static str,
    count: String,
    rows: Vec<AnyElement>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let head = design::section_head(id, title, ladder, theme).child(count);
    std::iter::once(head.into_any_element())
        .chain(rows)
        .collect()
}

pub(crate) fn policies(
    view: &Members,
    policies: &Entity<Policies>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let (count, rows) = policy_rows(view, policies, cx, ladder, theme);
    section(
        "members-policies",
        say!(policies),
        count,
        rows,
        ladder,
        theme,
    )
}

fn body(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(space::BLOCK)
}

pub(crate) fn group_page(
    view: &Members,
    open: &Entity<OpenGroup>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let read = open.get();
    let is_coming = matches!(&*read.group, Loadable::Idle | Loadable::Loading(_));
    let title = match &*read.group {
        Loadable::Ready(Some(found)) | Loadable::Reloading(Some(found), _) => found.name.clone(),
        _ => words::group_title(read.id),
    };
    let about = match &*read.group {
        Loadable::Ready(Some(found)) | Loadable::Reloading(Some(found), _) => {
            manager(view, &found.manager, cx, ladder, theme)
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => {
            quiet("members-no-group", say!(ownership_holds_no_group_by), theme)
        }
        Loadable::Failed(refusal) => {
            let read = OpenGroup::read_group;
            crate::again("members-group", refusal, (open, read), ladder, theme).into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "members-group-reading";
            let manager = design::coming(id, say!(reading_group), ladder, theme);
            manager.rows(Lead::Face, 1).build().into_any_element()
        }
    };
    let (policies_count, policies) = policy_rows(view, &read.policies, cx, ladder, theme);
    let (members_count, people) = member_rows(view, open, cx, ladder, theme);
    let column = body("members-group")
        .child(about)
        .children(section(
            "members-group-members",
            say!(members),
            members_count,
            people,
            ladder,
            theme,
        ))
        .children(section(
            "members-group-policies",
            say!(policies),
            policies_count,
            policies,
            ladder,
            theme,
        ));
    design::page(
        "members-group-page",
        title,
        over_the_roster(view, cx),
        ladder,
        theme,
    )
    .when(is_coming, design::Page::still_read)
    .caption(words::group_title(read.id))
    .child(column)
    .into_any_element()
}

fn manager(
    view: &Members,
    manager: &Party,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let names = view.names();
    let (label, opens) = match manager {
        Party::Account(number) => (name_or_number(names, *number), Some(Page::Member(*number))),
        Party::Group(group) => (names.group(*group), Some(Page::Group(*group))),
        Party::Program(_) | Party::Vote => (policy_view::party(manager, names), None),
    };
    let row = design::row("members-group-manager", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(design::row_title(
            say!(managed_by),
            ladder,
            theme,
        )))
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(label),
        );
    match opens {
        Some(page) => design::pressed(row, ladder)
            .when_some(view.link_to(page), |row, address| row.resource(address))
            .role(Role::Button)
            .focusable()
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.open_page(page, cx)))
            .child(design::chevron(ladder, theme))
            .into_any_element(),
        None => row.into_any_element(),
    }
}

fn member_rows(
    view: &Members,
    open: &Entity<OpenGroup>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let read = open.get();
    let id = "members-group-members-reading";
    if let Some(instead) = instead(
        id,
        &read.members,
        (say!(reading_group), Lead::Face),
        (open, OpenGroup::read_members),
        ladder,
        theme,
    ) {
        return (String::new(), vec![instead]);
    }
    if read.members.rows().is_empty() {
        return (
            "0".to_owned(),
            vec![quiet("members-group-empty", say!(no_one_is_in_this), theme)],
        );
    }
    let names = view.names();
    let people = read.members.rows().iter();
    let mut rows: Vec<AnyElement> = people
        .map(|&number| {
            let name = name_or_number(names, number);
            design::pressed(
                design::row(format!("members-group-member-{number}"), ladder, theme),
                ladder,
            )
            .when_some(view.link_to(Page::Member(number)), |row, address| {
                row.resource(address)
            })
            .min_h(ladder.row_tall)
            .role(Role::Button)
            .aria_label(spoken(names, number))
            .focusable()
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| {
                view.open_page(Page::Member(number), cx)
            }))
            .child(
                design::row_words(design::one_line(div(), ladder).child(name))
                    .child(design::row_caption(words::account(number), ladder, theme)),
            )
            .child(design::chevron(ladder, theme))
            .into_any_element()
        })
        .collect();
    rows.extend(more(
        ("members-group-members-more", say!(members_in_text)),
        read.members.further(),
        open,
        members,
        ladder,
        theme,
    ));
    (count(&read.members), rows)
}

pub(crate) fn policy_page_of(
    view: &Members,
    id: PolicyId,
    policy: &Entity<PolicyPage>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let read = policy.get();
    let named = read.title();
    let is_coming = named.is_none() && !read.is_whole();
    let title = named.unwrap_or_else(|| words::policy_title(id));
    let number = Some(words::policy_title(id)).filter(|number| is_coming || *number != title);
    let stays = |_: &mut App| {};
    let shown = page::render(policy, "members-policy", &view.chain, stays, ladder, theme);
    let column = body("members-policy").child(shown);
    design::page(
        "members-policy-page",
        title,
        over_the_roster(view, cx),
        ladder,
        theme,
    )
    .when(is_coming, design::Page::still_read)
    .when_some(number, |page, number| page.caption(number))
    .child(column)
    .into_any_element()
}
