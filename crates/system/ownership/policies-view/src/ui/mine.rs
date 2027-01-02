//! The first page: the reader's own policies in words, and what their new items start on, scope by scope.
use ownership_contract::{Policy, PolicyId, Scope};
use view::accounts::Names;
use view::design::{Ladder, Nav};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, ElementId, Stateful};

use super::{glyph, line, unread};
use crate::edit::Sheet;
use crate::mine::Mine;
use crate::{Policies, words};

const READING: Words = crate::sentences::reading_your_policies;

pub(super) fn page(
    view: &Policies,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let me = view.session.account;
    let reader = me.map_or_else(Wearer::unknown, |me| view.accounts.faces().of(me));
    design::page(
        "policies-page",
        say!(policies),
        Nav::root(reader),
        ladder,
        theme,
    )
    .child(super::column("policies-column").child(pane(view, cx, ladder, theme)))
    .into_any_element()
}

fn pane(view: &Policies, cx: &mut Context<Policies>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let is_nobody = !view.session.chain_id.is_empty() & view.session.account.is_none();
    if is_nobody {
        let nobody = line(
            "policies/nobody",
            say!(policies_belong_to_account),
            ladder,
            theme,
        );
        return nobody.into_any_element();
    }
    match &*view.mine {
        Loadable::Ready(mine) | Loadable::Reloading(mine, _) => {
            listed(mine, view.accounts.names(), cx, ladder, theme).into_any_element()
        }
        Loadable::Failed(refusal) => {
            let again =
                cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.read_mine(cx));
            unread("policies/mine", refusal, again, ladder, theme).into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let policies = design::coming("policies/loading", READING, ladder, theme);
            let policies = policies.rows(design::Lead::Icon, design::placeholder::ROWS);
            policies.build().into_any_element()
        }
    }
}

fn listed(
    mine: &Mine,
    names: &Names,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let new = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| {
        view.open_sheet(Sheet::Edit(None), cx)
    });
    let policies: Vec<_> = view::keyed(&mine.policies, |policy| format!("policies/{}", policy.id))
        .map(|(row_id, policy)| policy_row(mine, row_id, policy, cx, ladder, theme))
        .collect();
    let defaults: Vec<_> = scopes(mine)
        .into_iter()
        .map(|scope| {
            let title = words::scope(&scope, &mine.kinds, names);
            default_row(mine, scope, title, cx, ladder, theme)
        })
        .collect();
    let none = mine.policies.is_empty().then(|| {
        line(
            "policies/none",
            say!(no_policies_yet_what_you),
            ladder,
            theme,
        )
    });
    div()
        .id("policies/mine")
        .flex()
        .flex_col()
        .w_full()
        .child(line(
            "policies/help",
            say!(policy_says_who_may_change),
            ladder,
            theme,
        ))
        .child(
            design::section_head("policies/list", say!(your_policies), ladder, theme)
                .child(mine.policies.len().to_string()),
        )
        .children(none)
        .children(policies)
        .child(
            design::row("policies/new", ladder, theme)
                .min_h(ladder.row_tall)
                .role(Role::Button)
                .focusable()
                .on_click(new)
                .child(design::lead(glyph("plus", ladder, theme)))
                .child(design::row_words(design::row_title(
                    say!(new_policy),
                    ladder,
                    theme,
                )))
                .child(design::chevron(ladder, theme)),
        )
        .child(design::section_head(
            "policies/defaults",
            say!(new_items_use),
            ladder,
            theme,
        ))
        .child(line(
            "policies/defaults/help",
            say!(what_each_new_item_of),
            ladder,
            theme,
        ))
        .children(defaults)
}

fn policy_row(
    mine: &Mine,
    row_id: ElementId,
    policy: &Policy,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = policy.id;
    let is_open = mine.open == Some(id);
    let built_in = mine.is_built_in(policy);
    let title = match built_in {
        true => say!(name_built_in, name = policy.name),
        false => policy.name.clone(),
    };
    let who = mine.writers(policy);
    let caption = match (built_in, policy.switched_to) {
        (true, _) => say!(who_never_changes, who),
        (false, Some(to)) => say!(removed_its_items_are_on, to = name_of(mine, Some(to))),
        (false, None) if policy.retired => say!(who_removed_its_items_keep, who),
        (false, None) => who,
    };
    let row = design::row(row_id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(glyph(
            if is_open { "lock-open" } else { "shield" },
            ladder,
            theme,
        )))
        .child(
            design::row_words(design::caption_lines(
                design::row_title(title, ladder, theme),
                ladder,
            ))
            .child(design::row_caption(caption, ladder, theme)),
        )
        .when(policy.retired, |row| row.opacity(0.6));
    let settled = built_in || policy.switched_to.is_some();
    if settled {
        return row;
    }
    let press = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
        view.open_sheet(Sheet::Actions(id), cx)
    });
    row.role(Role::Button)
        .focusable()
        .on_click(press)
        .child(design::chevron(ladder, theme))
}

fn scopes(mine: &Mine) -> Vec<Scope> {
    let mut programs: Vec<String> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();
    for kind in mine.kinds.iter() {
        if !programs.contains(&kind.program) {
            programs.push(kind.program.clone());
        }
        if !kinds.contains(&kind.name) {
            kinds.push(kind.name.clone());
        }
    }
    for default in &mine.defaults {
        match &default.scope {
            Scope::Program(program) if !programs.contains(program) => {
                programs.push(program.clone())
            }
            Scope::Kind(kind) if !kinds.contains(kind) => kinds.push(kind.clone()),
            _ => {}
        }
    }
    std::iter::once(Scope::Global)
        .chain(programs.into_iter().map(Scope::Program))
        .chain(kinds.into_iter().map(Scope::Kind))
        .collect()
}

fn slug(scope: &Scope) -> String {
    match scope {
        Scope::Global => "all".to_owned(),
        Scope::Program(program) => format!("program-{program}"),
        Scope::Kind(kind) => format!("kind-{kind}"),
    }
}

fn default_row(
    mine: &Mine,
    scope: Scope,
    title: String,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let caption = match mine.default_of(&scope) {
        Some(id) => name_of(mine, Some(id)),
        None if matches!(scope, Scope::Global) => name_of(mine, mine.inherited(&scope)),
        None => say!(inherit_scope, scope = name_of(mine, mine.inherited(&scope))),
    };
    let id = format!("policies/default/{}", slug(&scope));
    let press = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
        view.open_sheet(Sheet::Default(scope.clone()), cx)
    });
    design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .focusable()
        .on_click(press)
        .child(
            design::row_words(design::row_title(title, ladder, theme))
                .child(design::row_caption(caption, ladder, theme)),
        )
        .child(design::chevron(ladder, theme))
}

pub(super) fn name_of(mine: &Mine, id: Option<PolicyId>) -> String {
    match id {
        None => ownership_contract::ONLY_ME.to_owned(),
        Some(id) => mine
            .policy(id)
            .map_or_else(|| format!("#{id}"), |policy| policy.name.clone()),
    }
}
