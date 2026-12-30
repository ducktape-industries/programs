//! The page of one policy: its facts, and the items it governs or the policy they follow now.
use ownership_contract::PolicyId;
use policy_view::facts::Facts;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use super::{caption, more, quiet, reads, unread};
use crate::called::hex;
use crate::policy::{OpenPolicy, Read, Under};
use crate::{Policies, words};

const ID: &str = "policies/policy";
const READING: Words = crate::sentences::reading_policy;

pub(super) fn page(
    view: &Policies,
    policy: &Entity<OpenPolicy>,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let open = policy.get();
    let number = words::policy_title(open.id);
    let named = open.title(view.reader().as_ref());
    let is_coming = matches!(&*open.read, Loadable::Idle | Loadable::Loading(_));
    let is_named = named.as_ref().is_some_and(|named| *named != number);
    let says_which = is_coming | is_named;
    let body = match &*open.read {
        Loadable::Ready(read) | Loadable::Reloading(read, _) => {
            stated(view, (policy, &open), read, ladder, theme)
        }
        Loadable::Failed(refusal) => {
            let again = reads(policy, OpenPolicy::reread);
            vec![unread(ID, refusal, again, ladder, theme).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let policy = design::coming(format!("{ID}/reading"), READING, ladder, theme);
            let policy = policy.facts(design::placeholder::ROWS);
            vec![policy.build().into_any_element()]
        }
    };
    let title = named.unwrap_or_else(|| number.clone());
    let nav = super::nav(view, cx);
    design::page("policies/policy-page", title, nav, ladder, theme)
        .when(is_coming, design::Page::still_read)
        .when(says_which, |page| page.caption(number))
        .child(super::column("policies/policy-column").children(body))
        .into_any_element()
}

fn stated(
    view: &Policies,
    (policy, open): (&Entity<OpenPolicy>, &OpenPolicy),
    read: &Read,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some(shown) = &read.policy else {
        return vec![quiet(
            "policies/no-policy",
            say!(no_policy_has_this_number),
            theme,
        )];
    };
    let chain = &view.session.chain_id;
    let reader = view.reader();
    let facts = Facts {
        policy: shown,
        reader: reader.as_ref(),
        names: &read.names,
        screens: view.screens(),
        chain,
    };
    let head = design::section_head(
        format!("{ID}/under"),
        say!(under_this_policy),
        ladder,
        theme,
    );
    let above = [
        facts.render(ID, ladder, theme).into_any_element(),
        head.into_any_element(),
    ];
    let under = match shown.switched_to {
        Some(to) => {
            let says = say!(its_items_follow_to_now, to);
            vec![quiet("policies/policy/followed", says, theme)]
        }
        None => items((policy, open), shown.id, chain, ladder, theme),
    };
    above.into_iter().chain(under).collect()
}

fn items(
    (policy, open): (&Entity<OpenPolicy>, &OpenPolicy),
    shown: PolicyId,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let is_reading = || {
        let items = design::coming(format!("{ID}/items/reading"), READING, ladder, theme);
        let items = items.rows(design::Lead::Icon, design::placeholder::ROWS);
        vec![items.build().into_any_element()]
    };
    let Some(paged) = open.items.as_ref().filter(|items| !items.is_loading()) else {
        return is_reading();
    };
    if let Some(refusal) = paged.failed() {
        let again = reads(policy, OpenPolicy::reread_items);
        let id = format!("{ID}/items");
        return vec![unread(&id, refusal, again, ladder, theme).into_any_element()];
    }
    if paged.rows().is_empty() {
        let empty = design::empty_state(
            format!("{ID}/none"),
            "shield",
            say!(no_items_are_linked_to),
            say!(program_may_still_name_this),
            ladder,
            theme,
        );
        return vec![empty.into_any_element()];
    }
    let rows = paged.rows().iter();
    let mut rows: Vec<AnyElement> = rows
        .map(|under| item(under, shown, chain, ladder, theme).into_any_element())
        .collect();
    let id = format!("{ID}/more");
    let names = (id.as_str(), say!(items_in_text));
    rows.extend(more(
        names,
        paged.further(),
        (policy, |open: &mut OpenPolicy| open.items.as_mut()),
        ladder,
        theme,
    ));
    rows
}

fn item(
    under: &Under,
    shown: PolicyId,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let linked = &under.linked;
    let key = format!("{ID}/item/{}/{}", linked.program, hex(&linked.key));
    let said = div().truncate().child(under.said.clone());
    let row = design::row(key, ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .child(design::row_words(said))
        .child(caption(under.hint(shown), ladder, theme));
    let Some(link) = under.link(chain) else {
        return row;
    };
    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
    design::pressed(row, ladder)
        .role(Role::Link)
        .aria_label(under.said.clone())
        .focusable()
        .on_click(open)
        .child(design::chevron(ladder, theme))
}
