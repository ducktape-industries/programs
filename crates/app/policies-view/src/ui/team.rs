//! The page of one team: who manages it, who is in it, and the policies it owns.
use ownership_contract::{Party, Policy, Writers};
use policy_view::facts::parties;
use view::accounts::Principal;
use view::design::{self, Ladder, Lead, placeholder};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::{caption, count, more, quiet, reads, section, unread};
use crate::team::{OpenTeam, members, policies};
use crate::{Page, Policies, words};

pub(super) fn page(
    view: &Policies,
    team: &Entity<OpenTeam>,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let open = team.get();
    let is_coming = matches!(&*open.team, Loadable::Idle | Loadable::Loading(_));
    let number = words::team_title(open.id);
    let (title, about) = match &*open.team {
        Loadable::Ready(Some(found)) | Loadable::Reloading(Some(found), _) => {
            let manager = manager(view, &found.manager, cx, ladder, theme);
            (found.name.clone(), manager)
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => {
            let nobody = quiet("policies/no-team", say!(ownership_holds_no_group_by), theme);
            (number.clone(), nobody)
        }
        Loadable::Failed(refusal) => {
            let again = reads(team, OpenTeam::read_team);
            let unread = unread("policies/team", refusal, again, ladder, theme);
            (number.clone(), unread.into_any_element())
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "policies/team/reading";
            let manager = design::coming(id, say!(reading_group), ladder, theme);
            let manager = manager.rows(Lead::Face, 1).build();
            (number.clone(), manager.into_any_element())
        }
    };
    let people = member_rows(view, (team, &open), ladder, theme);
    let owned = policy_rows(view, (team, &open), cx, ladder, theme);
    let column = super::column("policies/team-column")
        .child(about)
        .children(section(
            "policies/team/members",
            say!(members),
            people,
            ladder,
            theme,
        ))
        .children(section(
            "policies/team/policies",
            say!(policies),
            owned,
            ladder,
            theme,
        ));
    design::page(
        "policies/team-page",
        title,
        super::nav(view, cx),
        ladder,
        theme,
    )
    .when(is_coming, design::Page::still_read)
    .caption(number)
    .child(column)
    .into_any_element()
}

/// What stands in place of a listing's rows: that they are read, that the read was refused, or that there are none.
fn instead<T: 'static>(
    id: &'static str,
    listing: &Paged<T, OpenTeam>,
    (is_reading, lead): (&'static str, Lead),
    none: &'static str,
    (team, again): (&Entity<OpenTeam>, super::Reads<OpenTeam>),
    ladder: &Ladder,
    theme: &Theme,
) -> Option<(String, Vec<AnyElement>)> {
    if let Some(refusal) = listing.failed() {
        let unread = unread(id, refusal, reads(team, again), ladder, theme);
        return Some((String::new(), vec![unread.into_any_element()]));
    }
    if listing.is_loading() {
        let rows = design::coming(id, is_reading, ladder, theme);
        let rows = rows.rows(lead, placeholder::ROWS).build();
        return Some((String::new(), vec![rows.into_any_element()]));
    }
    let is_empty = listing.rows().is_empty();
    is_empty.then(|| ("0".to_owned(), vec![quiet(id, none, theme)]))
}

/// A row that opens the page of a person, a team or a policy on whichever screen shows it, where one does.
fn opens(row: Stateful<Div>, link: Option<String>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let Some(link) = link else {
        return row.into_any_element();
    };
    let address = link.clone();
    design::pressed(row, ladder)
        .resource(address)
        .role(Role::Link)
        .focusable()
        .on_click(move |_, _, cx| cx.host().open_link(&link))
        .child(design::chevron(ladder, theme))
        .into_any_element()
}

fn manager(
    view: &Policies,
    manager: &Party,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let called = policy_view::party(manager, view.accounts.names());
    let title = design::row_title(say!(managed_by), ladder, theme);
    let row = design::row("policies/team/manager", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::row_words(title))
        .child(caption(called, ladder, theme));
    if let Party::Group(id) = *manager {
        let open = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
            view.open(Page::Team(id), cx)
        });
        return design::pressed(row, ladder)
            .when_some(view.link_to(Page::Team(id)), |row, address| {
                row.resource(address)
            })
            .role(Role::Button)
            .focusable()
            .on_click(open)
            .child(design::chevron(ladder, theme))
            .into_any_element();
    }
    let link = view.screens().party(&view.session.chain_id, manager);
    opens(row, link, ladder, theme)
}

fn member_rows(
    view: &Policies,
    (team, open): (&Entity<OpenTeam>, &OpenTeam),
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let listing = &open.members;
    if let Some(instead) = instead(
        "policies/team/members-reading",
        listing,
        (say!(reading_group), Lead::Face),
        say!(no_one_is_in_this),
        (team, OpenTeam::read_members),
        ladder,
        theme,
    ) {
        return instead;
    }
    let names = view.accounts.names();
    let member = |&number: &u64| {
        let name = names.called_or_number(number).unwrap_or_default();
        let spoken = names.spoken(&Principal::Account(number));
        let words = design::row_words(design::one_line(div(), ladder).child(name));
        let numbered = design::row_caption(words::account(number), ladder, theme);
        let person = Party::Account(number);
        let link = view.screens().party(&view.session.chain_id, &person);
        let row = design::row(format!("policies/team/member/{number}"), ladder, theme)
            .min_h(ladder.row_tall)
            .when(link.is_some(), |row| row.aria_label(spoken))
            .child(words.child(numbered));
        opens(row, link, ladder, theme)
    };
    let mut rows: Vec<AnyElement> = listing.rows().iter().map(member).collect();
    rows.extend(more(
        ("policies/team/members-more", say!(members_in_text)),
        listing.further(),
        (team, members),
        ladder,
        theme,
    ));
    (count(listing), rows)
}

fn policy_rows(
    view: &Policies,
    (team, open): (&Entity<OpenTeam>, &OpenTeam),
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> (String, Vec<AnyElement>) {
    let listing = &open.policies;
    if let Some(instead) = instead(
        "policies/team/policies-reading",
        listing,
        (say!(reading_its_policies), Lead::Icon),
        say!(owns_no_policies),
        (team, OpenTeam::read_policies),
        ladder,
        theme,
    ) {
        return instead;
    }
    let owned = listing.rows().iter();
    let mut rows: Vec<AnyElement> = owned
        .map(|policy| policy_row(policy, view, cx, ladder, theme))
        .collect();
    rows.extend(more(
        ("policies/team/policies-more", say!(policies_in_text)),
        listing.further(),
        (team, policies),
        ladder,
        theme,
    ));
    (count(listing), rows)
}

fn policy_row(
    policy: &Policy,
    view: &Policies,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = policy.id;
    let (reader, names) = (view.reader(), view.accounts.names());
    let reader = reader.as_ref();
    let writers = policy_view::writers(&policy.write, &policy.owner, reader, names);
    let named: Vec<String> = match policy.write {
        Writers::Anyone => Vec::new(),
        Writers::Owner | Writers::Listed(_) => parties(policy)
            .iter()
            .filter(|party| Some(*party) != reader)
            .map(|party| policy_view::party(party, names))
            .collect(),
    };
    let retired = policy.retired.then(|| {
        let id = format!("policies/team/policy/{id}/retired");
        design::badge(id, say!(retired), ladder, theme.muted, theme.surface)
    });
    let name = policy_view::policy_name(policy, reader);
    let words = design::row_words(design::one_line(div(), ladder).child(name.clone()));
    let caption = view.accounts.once_named(
        design::row_caption(writers.clone(), ladder, theme),
        named.iter().map(String::as_str),
    );
    let icon = design::icon("shield", ladder.icon_row).text_color(theme.muted);
    let open = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
        view.open(Page::Policy(id), cx)
    });
    let row = design::row(format!("policies/team/policy/{id}"), ladder, theme);
    design::pressed(row, ladder)
        .when_some(view.link_to(Page::Policy(id)), |row, address| {
            row.resource(address)
        })
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(name)
        .aria_description(writers)
        .focusable()
        .on_click(open)
        .child(design::lead(icon))
        .child(words.child(caption))
        .children(retired)
        .child(design::chevron(ladder, theme))
        .into_any_element()
}
