//! What Members shows of the ownership program, for both trees: the policies an account or a
//! group owns, a group's manager and members, and one policy's page, each listing read a page at
//! a time as far as Show more reaches.
use std::collections::BTreeMap;

use ownership_contract::{Contract as Ownership, PageRequest, Party, Policy, PolicyId};
use policy_view::page::{self, PolicyPage};
use view::design::{self, Kind, Ladder, Nav, space};
use view::host::Error;
use view::methods::Change;
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::{Members, Page, name_or_number, words};

// The ownership reads of the page on top, made again whenever another page comes on top.
#[derive(Default)]
pub(crate) struct Owned {
    shown: Option<Page>,
    policies: Option<Paged<Policy, Members>>,
    group: Reread<Option<ownership_contract::Group>>,
    members: Option<Paged<u64, Members>>,
    policy: PolicyPage<Members>,
}

pub(crate) fn follow(
    cx: &mut Context<Members>,
    each: impl FnMut(&mut Members, Result<Option<Change>, Error>, &mut Context<Members>) + 'static,
) -> Task<()> {
    let governing = ownership_contract::ask::Effective {
        program: String::new(),
        key: Vec::new(),
    };
    let policies = ownership_contract::ask::Policies {
        owner: Party::Vote,
        page: PageRequest::every(),
    };
    let linked = ownership_contract::ask::Linked {
        policy: Default::default(),
        page: PageRequest::every(),
    };
    let group = ownership_contract::ask::Group { id: 0 };
    let joined = ownership_contract::ask::Members {
        group: 0,
        page: PageRequest::every(),
    };
    cx.follow_reads::<Ownership>(&[&governing, &policies, &linked, &group, &joined], each)
}

fn policy_page(view: &mut Members) -> &mut PolicyPage<Members> {
    &mut view.owned.policy
}

impl Members {
    pub(crate) fn show_owned(&mut self, cx: &mut Context<Self>) {
        let top = *self.pages.top();
        if self.owned.shown == Some(top) {
            return;
        }
        self.owned = Owned {
            shown: Some(top),
            ..Owned::default()
        };
        match top {
            Page::Roster => {}
            Page::Member(number) => {
                self.owned.policies = Some(owned_policies(Party::Account(number), cx));
            }
            Page::Group(group) => {
                self.owned.policies = Some(owned_policies(Party::Group(group), cx));
                self.owned.members = Some(group_members(group, cx));
                self.read_group(group, cx);
            }
            Page::Policy(id) => page::open(self, policy_page, page::Shows::Policy(id), cx),
        }
    }

    fn read_group(&mut self, group: u64, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.owned.group,
            move |_, cx| read_group(cx.host(), group),
            move |view, cx| {
                if view.owned.shown == Some(Page::Group(group)) {
                    view.read_group(group, cx);
                }
            },
        );
    }

    pub(crate) fn ownership_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let change = change.as_ref();
        let touched = |query: ownership_contract::Query| {
            change.is_none_or(|change| change.touches::<Ownership, _>(&query))
        };
        match self.owned.shown {
            Some(Page::Member(number)) => {
                let moved = touched(policies_query(Party::Account(number)));
                reread(self.owned.policies.as_mut(), moved, cx);
            }
            Some(Page::Group(group)) => {
                let moved = touched(policies_query(Party::Group(group)));
                reread(self.owned.policies.as_mut(), moved, cx);
                let joined = touched(ownership_contract::Query::Members {
                    group,
                    page: PageRequest::every(),
                });
                reread(self.owned.members.as_mut(), joined, cx);
                if touched(ownership_contract::Query::Group { id: group }) {
                    self.read_group(group, cx);
                }
            }
            Some(Page::Policy(_)) => page::moved(self, policy_page, change, cx),
            Some(Page::Roster) | None => {}
        }
    }

    pub(crate) fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if *self.pages.top() == page {
            return;
        }
        self.pages.push(page);
        self.moved(cx);
    }
}

fn policies_query(owner: Party) -> ownership_contract::Query {
    ownership_contract::Query::Policies {
        owner,
        page: PageRequest::every(),
    }
}

fn reread<T: PartialEq + 'static>(
    paged: Option<&mut Paged<T, Members>>,
    touched: bool,
    cx: &mut Context<Members>,
) {
    if let Some(paged) = paged.filter(|_| touched) {
        paged.reread(cx);
    }
}

fn owned_policies(owner: Party, cx: &mut Context<Members>) -> Paged<Policy, Members> {
    let host = cx.host();
    Paged::new(
        move |after| {
            let reply = host.query(ownership_contract::ask::Policies {
                owner: owner.clone(),
                page: PageRequest { after, limit: None },
            });
            async move { reply.await.map(|page| (page.items, page.next)) }
        },
        owned_policies_slot,
        cx,
    )
}

fn owned_policies_slot(view: &mut Members) -> Option<&mut Paged<Policy, Members>> {
    view.owned.policies.as_mut()
}

fn group_members(group: u64, cx: &mut Context<Members>) -> Paged<u64, Members> {
    let host = cx.host();
    Paged::new(
        move |after| {
            let reply = host.query(ownership_contract::ask::Members {
                group,
                page: PageRequest { after, limit: None },
            });
            async move { reply.await.map(|page| (page.items, page.next)) }
        },
        group_members_slot,
        cx,
    )
}

fn group_members_slot(view: &mut Members) -> Option<&mut Paged<u64, Members>> {
    view.owned.members.as_mut()
}

async fn read_group(host: Host, id: u64) -> Result<Option<ownership_contract::Group>, Error> {
    host.query(ownership_contract::ask::Group { id }).await
}

// A listing as far as it is read: its rows, whether it goes on, and what stands in their place.
struct Listing<T> {
    rows: Vec<T>,
    goes_on: bool,
    instead: Option<String>,
    reading: bool,
}

fn listing<T: Clone>(paged: &Option<Paged<T, Members>>, reading: &'static str) -> Listing<T> {
    let Some(paged) = paged else {
        return Listing {
            rows: Vec::new(),
            goes_on: false,
            instead: Some(reading.to_owned()),
            reading: true,
        };
    };
    let (instead, reads) = match (paged.failed(), paged.is_loading()) {
        (Some(refusal), _) => (Some(design::sentence(refusal)), false),
        (None, true) => (Some(reading.to_owned()), true),
        (None, false) => (None, false),
    };
    Listing {
        rows: paged.rows().to_vec(),
        goes_on: paged.goes_on(),
        instead,
        reading: reads,
    }
}

impl<T> Listing<T> {
    fn count(&self) -> String {
        match self.goes_on {
            true => format!("{}+", self.rows.len()),
            false => self.rows.len().to_string(),
        }
    }
}

fn more<T: PartialEq + 'static>(
    id: &'static str,
    goes_on: bool,
    slot: fn(&mut Members) -> Option<&mut Paged<T, Members>>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    if !goes_on {
        return None;
    }
    let press = cx.listener(move |view: &mut Members, _: &ClickEvent, _, cx| {
        if let Some(paged) = slot(view) {
            let next = paged.rows().len() + 1;
            paged.show(0..next, cx);
        }
    });
    let button = design::button(id, page::MORE, ladder, theme, press)
        .kind(Kind::Outline)
        .small();
    Some(
        div()
            .px(space::BLOCK)
            .py(space::XS)
            .child(button)
            .into_any_element(),
    )
}

fn quiet(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .px(space::BLOCK)
        .py(space::SM)
        .child(design::quiet(text, theme))
        .into_any_element()
}

fn reading(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .px(space::BLOCK)
        .py(space::SM)
        .child(design::waiting("reading", text, theme))
        .into_any_element()
}

pub(crate) fn policy_rows(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let listing = listing(&view.owned.policies, words::READING_POLICIES);
    if let Some(instead) = &listing.instead {
        return (
            String::new(),
            vec![match listing.reading {
                true => reading("members-policies-reading", instead.clone(), theme),
                false => quiet("members-policies-reading", instead.clone(), theme),
            }],
        );
    }
    if listing.rows.is_empty() {
        return (
            "0".to_owned(),
            vec![quiet("members-no-policies", words::NO_POLICIES, theme)],
        );
    }
    let names: BTreeMap<u64, String> = view
        .all()
        .iter()
        .map(|row| (row.number, row.name.clone()))
        .collect();
    let reader = view.me.map(Party::Account);
    let mut rows: Vec<AnyElement> = listing
        .rows
        .iter()
        .map(|policy| policy_row(policy, &names, reader.as_ref(), cx, ladder, theme))
        .collect();
    rows.extend(more(
        "members-policies-more",
        listing.goes_on,
        owned_policies_slot,
        cx,
        ladder,
        theme,
    ));
    (listing.count(), rows)
}

fn policy_row(
    policy: &Policy,
    names: &BTreeMap<u64, String>,
    reader: Option<&Party>,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id: PolicyId = policy.id;
    let writers = policy_view::writers(&policy.write, &policy.owner, reader, names);
    let retired = policy.retired.then(|| {
        design::badge(
            format!("members-policy-{id}-retired"),
            words::RETIRED,
            ladder,
            theme.muted,
            theme.surface,
        )
    });
    design::pressed(
        design::row(format!("members-policy-{id}"), ladder, theme),
        ladder,
    )
    .min_h(ladder.row_tall)
    .role(Role::Button)
    .aria_label(policy.name.clone())
    .aria_description(writers.clone())
    .focusable()
    .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| view.open_page(Page::Policy(id), cx)))
    .child(design::lead(
        design::icon("shield", ladder.icon_row).text_color(theme.muted),
    ))
    .child(
        design::row_words(div().truncate().child(policy.name.clone()))
            .child(design::row_caption(writers, ladder, theme)),
    )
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
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let (count, rows) = policy_rows(view, cx, ladder, theme);
    section(
        "members-policies",
        words::POLICIES,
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
    group: u64,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let back = cx.listener(|view, _: &ClickEvent, _, cx| view.step_back(cx));
    let found = view.owned.group.ready().cloned().flatten();
    let title = found
        .as_ref()
        .map_or_else(|| words::group_title(group), |found| found.name.clone());
    let about = match (&*view.owned.group, &found) {
        (_, Some(found)) => manager(view, &found.manager, cx, ladder, theme),
        (Loadable::Failed(refusal), None) => {
            quiet("members-group-reading", design::sentence(refusal), theme)
        }
        (Loadable::Ready(_) | Loadable::Reloading(..), None) => {
            quiet("members-no-group", words::NO_GROUP, theme)
        }
        (Loadable::Idle | Loadable::Loading(_), None) => {
            reading("members-group-reading", words::READING_GROUP, theme)
        }
    };
    let (policies_count, policies) = policy_rows(view, cx, ladder, theme);
    let (members_count, people) = member_rows(view, cx, ladder, theme);
    let column = body("members-group")
        .child(about)
        .children(section(
            "members-group-members",
            words::GROUP_MEMBERS,
            members_count,
            people,
            ladder,
            theme,
        ))
        .children(section(
            "members-group-policies",
            words::POLICIES,
            policies_count,
            policies,
            ladder,
            theme,
        ));
    design::page(
        "members-group-page",
        title,
        Nav::back(view.pages.depth(), back),
        ladder,
        theme,
    )
    .caption(words::group_title(group))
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
    let rows = view.all();
    let (label, opens) = match manager {
        Party::Account(number) => (name_or_number(rows, *number), Some(Page::Member(*number))),
        Party::Group(group) => (words::group_title(*group), Some(Page::Group(*group))),
        Party::Program(_) | Party::Vote => (policy_view::party(manager, &BTreeMap::new()), None),
    };
    let row = design::row("members-group-manager", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(design::row_title(
            words::MANAGER,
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
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let listing = listing(&view.owned.members, words::READING_GROUP);
    if let Some(instead) = &listing.instead {
        return (
            String::new(),
            vec![match listing.reading {
                true => reading("members-group-members-reading", instead.clone(), theme),
                false => quiet("members-group-members-reading", instead.clone(), theme),
            }],
        );
    }
    if listing.rows.is_empty() {
        return (
            "0".to_owned(),
            vec![quiet("members-group-empty", words::NO_GROUP_MEMBERS, theme)],
        );
    }
    let roster = view.all();
    let mut rows: Vec<AnyElement> = listing
        .rows
        .iter()
        .map(|&number| {
            let name = name_or_number(roster, number);
            design::pressed(
                design::row(format!("members-group-member-{number}"), ladder, theme),
                ladder,
            )
            .min_h(ladder.row_tall)
            .role(Role::Button)
            .aria_label(name.clone())
            .focusable()
            .on_click(cx.listener(move |view, _: &ClickEvent, _, cx| {
                view.open_page(Page::Member(number), cx)
            }))
            .child(
                design::row_words(div().truncate().child(name)).child(design::row_caption(
                    words::account(number),
                    ladder,
                    theme,
                )),
            )
            .child(design::chevron(ladder, theme))
            .into_any_element()
        })
        .collect();
    rows.extend(more(
        "members-group-members-more",
        listing.goes_on,
        group_members_slot,
        cx,
        ladder,
        theme,
    ));
    (listing.count(), rows)
}

pub(crate) fn policy_page_of(
    view: &Members,
    id: PolicyId,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let back = cx.listener(|view, _: &ClickEvent, _, cx| view.step_back(cx));
    let title = view
        .owned
        .policy
        .title()
        .unwrap_or_else(|| words::policy_title(id));
    let column = body("members-policy").child(page::render(
        &view.owned.policy,
        "members-policy",
        &view.chain,
        policy_page,
        cx,
        ladder,
        theme,
    ));
    design::page(
        "members-policy-page",
        title,
        Nav::back(view.pages.depth(), back),
        ladder,
        theme,
    )
    .caption(words::policy_title(id))
    .child(column)
    .into_any_element()
}
