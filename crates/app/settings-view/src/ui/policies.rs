//! The Policies pane, alike on both designs (each passes its ladder): the reader's policies in
//! words, what new items in each scope use, and the sheets that make, edit, remove and switch a
//! policy and set a default. It reads the state and writes only through `policies.rs`.
use ownership_contract::{Party, Policy, PolicyId, Scope};
use policy_view::{Holdings, KINDS, PROGRAMS};
use view::design::{Kind as ButtonKind, Ladder};
use view::prelude::*;
use view::{Div, ElementId, Stateful, Svg};

use crate::Settings;
use crate::policies::{OpenSheet, problem_text};
use crate::state::{Choice, Form, PolicySheet};
use crate::ui::shared::CHOICES_REST_AT;
use crate::words;

const SHEET: &str = "settings/policies/sheet";
const READING: Words = crate::sentences::reading_your_policies;

pub(crate) fn pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match &*view.holdings {
        Loadable::Ready(holdings) | Loadable::Reloading(holdings, _) => {
            listed(holdings, cx, ladder, theme).into_any_element()
        }
        Loadable::Failed(refusal) => {
            let retry =
                cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.refresh_policies(cx));
            design::refused(
                "settings/policies",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let policies = design::coming("settings/policies/loading", READING, ladder, theme);
            let policies = policies.rows(design::Lead::Icon, design::placeholder::ROWS);
            policies.build().into_any_element()
        }
    }
}

fn listed(
    holdings: &Holdings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let new = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| {
        v.open_policy_sheet(PolicySheet::Edit(None), cx)
    });
    let policies: Vec<_> = view::keyed(&holdings.policies, |policy| {
        format!("settings/policies/{}", policy.id)
    })
    .map(|(row_id, policy)| policy_row(holdings, row_id, policy, cx, ladder, theme))
    .collect();
    let defaults: Vec<_> = scopes(holdings)
        .into_iter()
        .map(|scope| default_row(holdings, scope, cx, ladder, theme))
        .collect();
    let none = holdings.policies.is_empty().then(|| {
        line(
            "settings/policies/none",
            say!(no_policies_yet_what_you),
            ladder,
            theme,
        )
    });
    div()
        .id("settings/policies")
        .flex()
        .flex_col()
        .w_full()
        .child(line(
            "settings/policies/help",
            say!(policy_says_who_may_change),
            ladder,
            theme,
        ))
        .child(
            design::section_head("settings/policies/list", say!(your_policies), ladder, theme)
                .child(holdings.policies.len().to_string()),
        )
        .children(none)
        .children(policies)
        .child(
            design::row("settings/policies/new", ladder, theme)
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
            "settings/policies/defaults",
            say!(new_items_use),
            ladder,
            theme,
        ))
        .child(line(
            "settings/policies/defaults/help",
            say!(what_each_new_item_of),
            ladder,
            theme,
        ))
        .children(defaults)
}

fn policy_row(
    holdings: &Holdings,
    row_id: ElementId,
    policy: &Policy,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = policy.id;
    let open = holdings.open == Some(id);
    let built_in = open || holdings.only_me == Some(id);
    let title = match built_in {
        true => say!(name_built_in, name = policy.name),
        false => policy.name.clone(),
    };
    let who = holdings.writers(policy);
    let caption = match (built_in, policy.switched_to) {
        (true, _) => say!(who_never_changes, who),
        (false, Some(to)) => say!(removed_its_items_are_on, to = name_of(holdings, Some(to))),
        (false, None) if policy.retired => say!(who_removed_its_items_keep, who),
        (false, None) => who,
    };
    let row = design::row(row_id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(glyph(
            if open { "lock-open" } else { "shield" },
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
    let press = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.open_policy_sheet(PolicySheet::Actions(id), cx)
    });
    row.role(Role::Button)
        .focusable()
        .on_click(press)
        .child(design::chevron(ladder, theme))
}

fn scopes(holdings: &Holdings) -> Vec<Scope> {
    let mut programs: Vec<String> = PROGRAMS.iter().map(|program| program.to_string()).collect();
    let mut kinds: Vec<String> = KINDS.iter().map(|kind| kind.name.to_owned()).collect();
    for default in &holdings.defaults {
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
    holdings: &Holdings,
    scope: Scope,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let caption = match holdings.default_of(&scope) {
        Some(id) => name_of(holdings, Some(id)),
        None => say!(
            inherit_scope,
            scope = name_of(holdings, holdings.inherited(&scope))
        ),
    };
    let title = policy_view::scope(&scope);
    let id = format!("settings/policies/default/{}", slug(&scope));
    let press = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.open_policy_sheet(PolicySheet::Default(scope.clone()), cx)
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

fn name_of(holdings: &Holdings, id: Option<PolicyId>) -> String {
    match id {
        None => ownership_contract::ONLY_ME.to_owned(),
        Some(id) => holdings
            .policy(id)
            .map_or_else(|| format!("#{id}"), |policy| policy.name.clone()),
    }
}

pub(crate) fn sheet(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = view.policy_sheet()?.get();
    let holdings = view.holdings.ready()?;
    let (label, body) = match &open.sheet {
        PolicySheet::Actions(id) => {
            let policy = holdings.policy(*id)?;
            let body = actions(holdings, policy, cx, ladder, theme);
            (policy.name.clone(), body)
        }
        PolicySheet::Edit(id) => {
            let policy = match id {
                Some(id) => Some(holdings.policy(*id)?),
                None => None,
            };
            let title = match policy {
                Some(policy) => say!(edit_name, name = policy.name),
                None => say!(new_policy).to_owned(),
            };
            let body = edit(view, (&open, policy), &title, cx, ladder, theme);
            (title, body)
        }
        PolicySheet::Remove(id) => {
            let policy = holdings.policy(*id)?;
            let title = say!(remove_name, name = policy.name);
            let body = remove(&open, policy, &title, cx, ladder, theme);
            (title, body)
        }
        PolicySheet::Move(id) => {
            let policy = holdings.policy(*id)?;
            let title = say!(move_everything_on_name, name = policy.name);
            let body = switch(&open, holdings, policy, &title, cx, ladder, theme);
            (title, body)
        }
        PolicySheet::Default(scope) => {
            let title = policy_view::scope(scope);
            let body = default(&open, holdings, scope, &title, cx, ladder, theme);
            (title, body)
        }
    };
    let close = cx.listener(|v: &mut Settings, _: &(), _, cx| v.close_policy_sheet(cx));
    let sheet = design::sheet(SHEET, label, ladder, theme).on_dismiss(close);
    let sheet = match open.sheet {
        PolicySheet::Edit(_) => {
            let scrolls = div()
                .id("settings/policies/scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body);
            sheet.detents(CHOICES_REST_AT).child(scrolls)
        }
        PolicySheet::Actions(_)
        | PolicySheet::Remove(_)
        | PolicySheet::Move(_)
        | PolicySheet::Default(_) => sheet.child(body),
    };
    Some(sheet.into_any_element())
}

fn actions(
    holdings: &Holdings,
    policy: &Policy,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = policy.id;
    let to = |sheet: PolicySheet| {
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.open_policy_sheet(sheet.clone(), cx)
        })
    };
    let head = design::sheet_head(format!("settings/policies/{id}/head"), theme)
        .child(div().text_type(ladder.body).child(policy.name.clone()))
        .child(note(holdings.writers(policy), theme.muted, ladder));
    let edit = design::sheet_row(
        format!("settings/policies/{id}/edit"),
        say!(edit),
        ladder,
        theme,
        to(PolicySheet::Edit(Some(id))),
    )
    .icon("pencil");
    let switch = design::sheet_row(
        format!("settings/policies/{id}/move"),
        say!(move_everything_on_it_to),
        ladder,
        theme,
        to(PolicySheet::Move(id)),
    )
    .icon("arrow-right-left");
    let remove = design::sheet_row(
        format!("settings/policies/{id}/remove"),
        say!(remove),
        ladder,
        theme,
        to(PolicySheet::Remove(id)),
    )
    .icon("trash")
    .danger();
    let live = !policy.retired;
    div()
        .flex()
        .flex_col()
        .child(head)
        .when(live, |column| column.child(edit))
        .child(switch)
        .when(live, |column| column.child(remove))
        .into_any_element()
}

fn edit(
    view: &Settings,
    (open, policy): (&OpenSheet, Option<&Policy>),
    title: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let form = &open.form;
    let busy = form.busy();
    let name = Input::new(
        "settings/policies/edit/name".to_owned(),
        &form.text,
        say!(name).to_owned(),
    )
    .placeholder(say!(team))
    .disabled(busy);
    let name = match busy {
        true => name,
        false => name.on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.save_policy(cx))),
    };
    let grant = open.grant(policy);
    let picked = Choice::ALL.iter().position(|choice| *choice == grant);
    let grants = design::segmented(
        "settings/policies/edit/write",
        say!(who_may_change_items_on),
        ladder,
        theme,
        picked,
        Choice::ALL.map(|choice| {
            (
                format!("settings/policies/edit/write/{}", choice.slug()).into(),
                choice.label().into(),
            )
        }),
        cx.processor(|v: &mut Settings, index: usize, _, cx| v.pick_grant(Choice::ALL[index], cx)),
    );
    let people = (grant == Choice::Specific)
        .then(|| people(view, open, &open.listed(policy), cx, ladder, theme));
    let save = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.save_policy(cx));
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.close_policy_sheet(cx));
    let verb = match policy {
        Some(_) => say!(save),
        None => say!(create_policy),
    };
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "settings/policies/edit/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("settings/policies/edit/form")
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(
                    design::field(name, ladder, theme)
                        .label(say!(name))
                        .when_some(
                            problem_text(form, say!(name_policy)),
                            design::Field::problem,
                        ),
                )
                .child(note(say!(who_may_change_items_on), theme.muted, ladder))
                .child(grants)
                .children(people)
                .child(verbs(
                    "settings/policies/edit",
                    [verb, say!(saving)],
                    busy,
                    save,
                    cancel,
                    ladder,
                    theme,
                )),
        )
        .into_any_element()
}

fn people(
    view: &Settings,
    open: &OpenSheet,
    listed: &[Party],
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let busy = open.person.busy();
    let rows: Vec<_> = view::keyed(listed, |party| {
        format!("settings/policies/edit/people/{}", party_id(party))
    })
    .map(|(row_id, party)| {
        let id = party_id(party);
        let name = policy_view::party(party, view.accounts.names());
        let removed = party.clone();
        let remove = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.remove_policy_person(&removed, cx)
        });
        div()
            .id(row_id)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_type(ladder.body)
                    .child(name.clone()),
            )
            .child(
                design::button(
                    format!("settings/policies/edit/people/{id}/remove"),
                    say!(remove),
                    ladder,
                    theme,
                    remove,
                )
                .named(words::acts_on(say!(remove), &name))
                .kind(ButtonKind::Quiet)
                .small(),
            )
    })
    .collect();
    let input = Input::new(
        "settings/policies/edit/person".to_owned(),
        &open.person.text,
        say!(add_someone_it_lets_write).to_owned(),
    )
    .placeholder(words::ADD_PERSON.prompt.said())
    .disabled(busy);
    let input = match busy {
        true => input,
        false => {
            input.on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.add_policy_person(cx)))
        }
    };
    let add = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.add_policy_person(cx));
    let label = match busy {
        true => words::ADD_PERSON.busy.said(),
        false => words::ADD_PERSON.verb.said(),
    };
    div()
        .id("settings/policies/edit/people")
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(rows)
        .when(listed.is_empty(), |people| {
            people.child(note(say!(add_people_by_name_or), theme.muted, ladder))
        })
        .child(
            design::field(input, ladder, theme)
                .label(say!(add_someone_it_lets_write))
                .when_some(
                    problem_text(&open.person, words::ADD_PERSON.empty.said()),
                    design::Field::problem,
                ),
        )
        .child(
            div().flex().child(
                design::button(
                    "settings/policies/edit/people/add",
                    label,
                    ladder,
                    theme,
                    add,
                )
                .kind(ButtonKind::Outline)
                .turns([words::ADD_PERSON.verb.said(), words::ADD_PERSON.busy.said()])
                .busy(busy),
            ),
        )
}

fn party_id(party: &Party) -> String {
    match party {
        Party::Account(number) => number.to_string(),
        Party::Program(program) => format!("program-{program}"),
        Party::Group(group) => format!("group-{group}"),
        Party::Vote => "vote".to_owned(),
    }
}

fn items(open: &OpenSheet, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let line = |said: String| note(said, theme.foreground, ladder).id("items");
    match &*open.items {
        Loadable::Ready(items) | Loadable::Reloading(items, _) => {
            design::announced(line(say!(on_it_now_items, items = items.said())))
        }
        Loadable::Failed(refusal) => design::alerted(line(design::sentence(refusal))),
        Loadable::Idle | Loadable::Loading(_) => {
            design::reading("items", say!(counting_items_on_it), theme)
        }
    }
}

fn remove(
    open: &OpenSheet,
    policy: &Policy,
    title: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = policy.id;
    let busy = open.form.busy();
    let submit =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.retire_policy(id, cx));
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.close_policy_sheet(cx));
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "settings/policies/remove/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("settings/policies/remove/form")
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(items(open, ladder, theme))
                .child(note(
                    say!(removed_it_still_governs_items),
                    theme.muted,
                    ladder,
                ))
                .children(refused(&open.form, ladder, theme))
                .child(verbs(
                    "settings/policies/remove",
                    [say!(remove), say!(removing)],
                    busy,
                    submit,
                    cancel,
                    ladder,
                    theme,
                )),
        )
        .into_any_element()
}

fn switch(
    open: &OpenSheet,
    holdings: &Holdings,
    policy: &Policy,
    title: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let from = policy.id;
    let targets: Vec<_> = holdings
        .live()
        .filter(|target| target.id != from)
        .map(|target| {
            let to = target.id;
            let press = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
                v.switch_policy(from, to, cx)
            });
            design::sheet_row(
                format!("settings/policies/move/{to}"),
                target.name.clone(),
                ladder,
                theme,
                press,
            )
            .hint(holdings.writers(target))
        })
        .collect();
    let nowhere = targets.is_empty();
    let busy = open.form.busy();
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "settings/policies/move/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("settings/policies/move/about")
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .px(design::space::BLOCK)
                .py(design::space::LG)
                .child(items(open, ladder, theme))
                .child(note(
                    if nowhere {
                        say!(you_have_no_other_policy)
                    } else {
                        say!(pick_policy_they_move_to)
                    },
                    theme.muted,
                    ladder,
                ))
                .when(busy, |about| {
                    let line = note(say!(working), theme.muted, ladder).id("working");
                    about.child(design::spinner_after(line, theme))
                }),
        )
        .children(targets)
        .children(refused(&open.form, ladder, theme))
        .into_any_element()
}

fn default(
    open: &OpenSheet,
    holdings: &Holdings,
    scope: &Scope,
    title: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let chosen = holdings.default_of(scope);
    let pick = |policy: Option<PolicyId>| {
        let scope = scope.clone();
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.set_default(scope.clone(), policy, cx)
        })
    };
    let in_use = |shown: bool, hint: String| match shown {
        true => say!(in_use_hint, hint),
        false => hint,
    };
    let inherit = design::sheet_row(
        "settings/policies/default/inherit",
        say!(inherit),
        ladder,
        theme,
        pick(None),
    )
    .hint(in_use(
        chosen.is_none(),
        name_of(holdings, holdings.inherited(scope)),
    ));
    let saving = open.form.busy().then(|| {
        let line = line("saving", say!(saving), ladder, theme);
        design::spinner_after(line, theme)
    });
    let rows: Vec<_> = holdings
        .live()
        .map(|policy| {
            let id = policy.id;
            design::sheet_row(
                format!("settings/policies/default/pick/{id}"),
                policy.name.clone(),
                ladder,
                theme,
                pick(Some(id)),
            )
            .hint(in_use(chosen == Some(id), holdings.writers(policy)))
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "settings/policies/default/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(inherit)
        .children(rows)
        .children(saving)
        .children(refused(&open.form, ladder, theme))
        .into_any_element()
}

fn line(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

fn note(text: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(text.into())
}

fn refused(form: &Form, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let said = problem_text(form, "")?;
    Some(
        design::alerted(div().id("refused"))
            .px(design::space::BLOCK)
            .pb(design::space::SM)
            .child(note(said, theme.danger, ladder)),
    )
}

fn glyph(name: &str, ladder: &Ladder, theme: &Theme) -> Svg {
    design::icon(name, ladder.icon_row).text_color(theme.muted)
}

fn verbs(
    base: &str,
    says: [&'static str; 2],
    busy: bool,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    design::form_verbs(
        design::button(
            format!("{base}/cancel"),
            say!(cancel),
            ladder,
            theme,
            cancel,
        )
        .kind(ButtonKind::Quiet)
        .enabled(!busy),
        design::button(
            format!("{base}/submit"),
            says[usize::from(busy)],
            ladder,
            theme,
            pressed,
        )
        .kind(ButtonKind::Primary)
        .turns(says)
        .busy(busy),
    )
}
