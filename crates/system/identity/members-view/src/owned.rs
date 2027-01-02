//! The policies an account owns, for both trees: read a page at a time as far as Show more reaches, each row a link to
//! the policy on the screen of whoever keeps them.
use ownership_role::{PageRequest, Party, Policy, PolicyId, Writers, ask};
use policy_view::Screens;
use view::Paged;
use view::design::{self, Further, Ladder, Lead, placeholder, space};
use view::prelude::*;

use crate::Members;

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
        .map(|policy| policy_row(policy, view, reader.as_ref(), ladder, theme))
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
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id: PolicyId = policy.id;
    let writers = policy_view::writers(&policy.write, &policy.owner, reader, view.names());
    let named: Vec<String> = match policy.write {
        Writers::Anyone => Vec::new(),
        Writers::Owner | Writers::Listed(_) => policy_view::facts::parties(policy)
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
    let icon = design::icon("shield", ladder.icon_row).text_color(theme.muted);
    let caption = view.accounts.once_named(
        design::row_caption(writers.clone(), ladder, theme),
        named.iter().map(String::as_str),
    );
    let row = design::row(format!("members-policy-{id}"), ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(icon))
        .child(words.child(caption))
        .children(retired);
    let shown_at = view
        .screens
        .ready()
        .map(|screens: &Screens| screens.policy(&view.chain, id));
    let Some(link) = shown_at.flatten() else {
        return row.into_any_element();
    };
    let address = link.clone();
    design::pressed(row, ladder)
        .resource(address)
        .role(Role::Link)
        .aria_label(name)
        .aria_description(writers)
        .focusable()
        .on_click(crate::opens(link))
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
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let (count, rows) = policy_rows(view, policies, ladder, theme);
    section(
        "members-policies",
        say!(policies),
        count,
        rows,
        ladder,
        theme,
    )
}
