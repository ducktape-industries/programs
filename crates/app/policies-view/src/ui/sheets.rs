//! The sheets over the first page: what a press on a policy offers, the form that makes or changes one, and the ones
//! that remove a policy, move its items to another and choose what new items start on.
use ownership_contract::{Party, Policy, PolicyId, Scope};
use view::design::{Kind as ButtonKind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::mine::name_of;
use super::{line, note};
use crate::edit::{Choice, Form, OpenSheet, Sheet};
use crate::mine::Mine;
use crate::{Policies, words};

const SHEET: &str = "policies/sheet";

pub(super) fn sheet(
    view: &Policies,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = view.shown_sheet()?.get();
    let mine = view.mine.ready()?;
    let (label, body) = match &open.sheet {
        Sheet::Actions(id) => {
            let policy = mine.policy(*id)?;
            let body = actions(mine, policy, cx, ladder, theme);
            (policy.name.clone(), body)
        }
        Sheet::Edit(id) => {
            let policy = match id {
                Some(id) => Some(mine.policy(*id)?),
                None => None,
            };
            let title = match policy {
                Some(policy) => say!(edit_name, name = policy.name),
                None => say!(new_policy).to_owned(),
            };
            let body = edit(view, (&open, policy), &title, cx, ladder, theme);
            (title, body)
        }
        Sheet::Remove(id) => {
            let policy = mine.policy(*id)?;
            let title = say!(remove_name, name = policy.name);
            let body = remove(&open, policy, &title, cx, ladder, theme);
            (title, body)
        }
        Sheet::Move(id) => {
            let policy = mine.policy(*id)?;
            let title = say!(move_everything_on_name, name = policy.name);
            let body = switch(&open, mine, policy, &title, cx, ladder, theme);
            (title, body)
        }
        Sheet::Default(scope) => {
            let title = words::scope(scope, &mine.kinds, view.accounts.names());
            let body = default(&open, mine, scope, &title, cx, ladder, theme);
            (title, body)
        }
    };
    let close = cx.listener(|view: &mut Policies, _: &(), _, cx| view.close_sheet(cx));
    let sheet = match &open.sheet {
        Sheet::Actions(_) | Sheet::Remove(_) => design::sheet(SHEET, label, ladder, theme),
        Sheet::Edit(_) | Sheet::Move(_) | Sheet::Default(_) => {
            design::changing_sheet(SHEET, label, ladder, theme)
        }
    };
    Some(sheet.on_dismiss(close).child(body).into_any_element())
}

fn actions(
    mine: &Mine,
    policy: &Policy,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = policy.id;
    let to = |sheet: Sheet| {
        cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
            view.open_sheet(sheet.clone(), cx)
        })
    };
    let head = design::sheet_head(format!("policies/{id}/head"), theme)
        .child(div().text_type(ladder.body).child(policy.name.clone()))
        .child(note(mine.writers(policy), theme.muted, ladder));
    let edit = design::sheet_row(
        format!("policies/{id}/edit"),
        say!(edit),
        ladder,
        theme,
        to(Sheet::Edit(Some(id))),
    )
    .icon("pencil");
    let switch = design::sheet_row(
        format!("policies/{id}/move"),
        say!(move_everything_on_it_to),
        ladder,
        theme,
        to(Sheet::Move(id)),
    )
    .icon("arrow-right-left");
    let remove = design::sheet_row(
        format!("policies/{id}/remove"),
        say!(remove),
        ladder,
        theme,
        to(Sheet::Remove(id)),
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
    view: &Policies,
    (open, policy): (&OpenSheet, Option<&Policy>),
    title: &str,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let form = &open.form;
    let busy = form.busy();
    let name = Input::new(
        "policies/edit/name".to_owned(),
        &form.text,
        say!(name).to_owned(),
    )
    .placeholder(say!(team))
    .disabled(busy);
    let name = match busy {
        true => name,
        false => name.on_submit(cx.listener(|view: &mut Policies, _: &(), _, cx| view.save(cx))),
    };
    let grant = open.grant(policy);
    let picked = Choice::ALL.iter().position(|choice| *choice == grant);
    let grants = design::segmented(
        "policies/edit/write",
        say!(who_may_change_items_on),
        ladder,
        theme,
        picked,
        Choice::ALL.map(|choice| {
            (
                format!("policies/edit/write/{}", choice.slug()).into(),
                choice.label().into(),
            )
        }),
        cx.processor(|view: &mut Policies, index: usize, _, cx| {
            view.pick_grant(Choice::ALL[index], cx)
        }),
    );
    let people = (grant == Choice::Specific)
        .then(|| people(view, open, &open.listed(policy), cx, ladder, theme));
    let save = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.save(cx));
    let cancel = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.close_sheet(cx));
    let verb = match policy {
        Some(_) => say!(save),
        None => say!(create_policy),
    };
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "policies/edit/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("policies/edit/form")
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(
                    design::field(name, ladder, theme)
                        .label(say!(name))
                        .when_some(
                            words::problem(form, say!(name_policy)),
                            design::Field::problem,
                        ),
                )
                .child(note(say!(who_may_change_items_on), theme.muted, ladder))
                .child(grants)
                .children(people)
                .child(verbs(
                    "policies/edit",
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
    view: &Policies,
    open: &OpenSheet,
    listed: &[Party],
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let busy = open.person.busy();
    let rows: Vec<_> = view::keyed(listed, |party| {
        format!("policies/edit/people/{}", party_id(party))
    })
    .map(|(row_id, party)| {
        let id = party_id(party);
        let name = policy_view::party(party, view.accounts.names());
        let removed = party.clone();
        let remove = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
            view.remove_person(&removed, cx)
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
                    format!("policies/edit/people/{id}/remove"),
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
        "policies/edit/person".to_owned(),
        &open.person.text,
        say!(add_someone_it_lets_write).to_owned(),
    )
    .placeholder(say!(name_account_number_or_program))
    .disabled(busy);
    let input = match busy {
        true => input,
        false => {
            input.on_submit(cx.listener(|view: &mut Policies, _: &(), _, cx| view.add_person(cx)))
        }
    };
    let add = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.add_person(cx));
    let label = match busy {
        true => say!(adding),
        false => say!(add),
    };
    div()
        .id("policies/edit/people")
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
                    words::problem(&open.person, say!(enter_name_account_number_or)),
                    design::Field::problem,
                ),
        )
        .child(
            div().flex().child(
                design::button("policies/edit/people/add", label, ladder, theme, add)
                    .kind(ButtonKind::Outline)
                    .turns([say!(add), say!(adding)])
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
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = policy.id;
    let busy = open.form.busy();
    let submit = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| view.retire(id, cx));
    let cancel = cx.listener(|view: &mut Policies, _: &ClickEvent, _, cx| view.close_sheet(cx));
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "policies/remove/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("policies/remove/form")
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
                    "policies/remove",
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
    mine: &Mine,
    policy: &Policy,
    title: &str,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let from = policy.id;
    let targets: Vec<_> = mine
        .live()
        .filter(|target| target.id != from)
        .map(|target| {
            let to = target.id;
            let press = cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
                view.switch(from, to, cx)
            });
            design::sheet_row(
                format!("policies/move/{to}"),
                target.name.clone(),
                ladder,
                theme,
                press,
            )
            .hint(mine.writers(target))
        })
        .collect();
    let nowhere = targets.is_empty();
    let busy = open.form.busy();
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "policies/move/head",
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            div()
                .id("policies/move/about")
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
    mine: &Mine,
    scope: &Scope,
    title: &str,
    cx: &mut Context<Policies>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let chosen = mine.default_of(scope);
    let pick = |policy: Option<PolicyId>| {
        let scope = scope.clone();
        cx.listener(move |view: &mut Policies, _: &ClickEvent, _, cx| {
            view.set_default(scope.clone(), policy, cx)
        })
    };
    let in_use = |shown: bool, hint: String| match shown {
        true => say!(in_use_hint, hint),
        false => hint,
    };
    let unset = match scope {
        Scope::Global => say!(by_default),
        Scope::Program(_) | Scope::Kind(_) => say!(inherit),
    };
    let inherit =
        design::sheet_row("policies/default/inherit", unset, ladder, theme, pick(None)).hint(
            in_use(chosen.is_none(), name_of(mine, mine.inherited(scope))),
        );
    let saving = open.form.busy().then(|| {
        let line = line("saving", say!(saving), ladder, theme);
        design::spinner_after(line, theme)
    });
    let rows: Vec<_> = mine
        .live()
        .map(|policy| {
            let id = policy.id;
            design::sheet_row(
                format!("policies/default/pick/{id}"),
                policy.name.clone(),
                ladder,
                theme,
                pick(Some(id)),
            )
            .hint(in_use(chosen == Some(id), mine.writers(policy)))
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "policies/default/head",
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

fn refused(form: &Form, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let said = words::problem(form, "")?;
    Some(
        design::alerted(div().id("refused"))
            .px(design::space::BLOCK)
            .pb(design::space::SM)
            .child(note(said, theme.danger, ladder)),
    )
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
