//! Connecting an agent with a key of its own, and the account its manager sees with or without conversations.
use identity_role::{Answering, Kind, Known, Ownership, Party, Standing};
use view::Div;
use view::design::{Ladder, space};
use view::prelude::*;

use super::{agent, caption, face_by_now, panel, refusal};
use crate::read::Detail;
use crate::{Agents, Arm, standing_toggle};

pub(super) fn offer(
    view: &Agents,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let fresh = !view.draft.again && view.draft.created.is_none();
    fresh.then(|| {
        let open = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
            view.external.connecting = true;
            view.notice = None;
            cx.notify();
        });
        let busy = view.acting.is_some() || view.draft.sending.is_some();
        div()
            .flex()
            .child(
                design::button(
                    "external-connect",
                    say!(connect_external_agent),
                    ladder,
                    theme,
                    open,
                )
                .kind(design::Kind::Outline)
                .enabled(!busy),
            )
            .into_any_element()
    })
}

pub(super) fn connect(view: &Agents, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
        view.external = Default::default();
        view.notice = None;
        cx.notify();
    });
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.create_external(cx));
    let busy = view.acting.is_some();
    let name = Input::new("external-name", &view.external.name, say!(name))
        .on_change(
            cx.listener(|view: &mut Agents, _: &view::wire::TextChange, _, cx| {
                if view.external.missing_name {
                    view.external.missing_name = false;
                    cx.notify();
                }
            }),
        )
        .on_submit(cx.listener(|view: &mut Agents, _: &(), _, cx| view.create_external(cx)))
        .disabled(busy);
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .max_w(px(560.))
        .child(caption(say!(external_intro), theme))
        .child(design::field(name, ladder, theme).label(say!(name)))
        .when(view.external.missing_name, |page| {
            page.child(refusal(
                "external-missing-name",
                say!(enter_agent_name).to_owned(),
                theme,
            ))
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::SM)
                .child(
                    design::button(
                        "external-create",
                        say!(create_account),
                        ladder,
                        theme,
                        create,
                    )
                    .kind(design::Kind::Primary)
                    .busy(busy),
                )
                .child(
                    design::button("external-cancel", say!(cancel), ladder, theme, cancel)
                        .kind(design::Kind::Quiet),
                ),
        )
}

pub(super) fn controls(
    view: &Agents,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let known = detail.account.as_ref().filter(|_| detail.external)?;
    let number = known.number;
    let alone = detail.setup.is_none();
    let may_run = matches!(known.kind(), Some(Kind::Program { script: None, .. }));
    let name = known.name.clone();
    let run =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.resume(number, &name, cx));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::LG)
            .when(alone, |page| {
                page.child(head(view, known, cx, theme, ladder))
                    .children(super::detail_refused(
                        "external-agent",
                        &view.detail(),
                        cx,
                        theme,
                        ladder,
                    ))
            })
            .when(may_run, |page| {
                page.child(
                    div().flex().child(
                        design::button(
                            "external-run",
                            say!(run_it_here_ellipsis),
                            ladder,
                            theme,
                            run,
                        )
                        .kind(design::Kind::Outline)
                        .enabled(view.acting.is_none()),
                    ),
                )
            })
            .child(answers(view, number, detail.ownership(), cx, theme, ladder))
            .child(key(view, known, cx, theme, ladder))
            .when(alone, |page| {
                page.child(standing(view, known, cx, theme, ladder))
            }),
    )
}

fn head(
    view: &Agents,
    known: &Known,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let agent = known.number;
    let rename = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
        view.arm(Arm::Rename(agent), window, cx)
    });
    let state = match known.standing {
        Standing::Suspended => say!(suspended),
        _ => say!(active),
    };
    let account = say!(account_agent, agent);
    let info = format!("{account} · {state} · {}", say!(runs_elsewhere));
    let who = div()
        .flex()
        .items_center()
        .gap(space::LG)
        .child(face_by_now(
            "agent-face",
            view,
            agent,
            None,
            px(40.),
            theme,
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .when(view.desktop, |who| {
                    who.child(design::heading("agent-name", known.name.clone(), 1, theme))
                })
                .child(caption(info, theme)),
        );
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(who)
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::SM)
                .child(
                    design::button("agent-rename", say!(rename_ellipsis), ladder, theme, rename)
                        .kind(design::Kind::Outline)
                        .enabled(view.acting.is_none()),
                )
                .children(view.photo_editor(agent).map(|visit| {
                    let open = cx.listener(move |_: &mut Agents, _: &ClickEvent, _, cx| {
                        cx.host().visit(visit.clone())
                    });
                    design::button("agent-photo", say!(change_photo), ladder, theme, open)
                        .kind(design::Kind::Outline)
                        .enabled(view.acting.is_none())
                })),
        )
        .when(view.desktop, |head| {
            head.children(agent::renaming(view, &known.name, agent, cx, theme, ladder))
        })
        .when(
            !view.desktop && view.arming == Some(Arm::Rename(agent)),
            |head| {
                head.child(super::phone::renaming(
                    view,
                    &known.name,
                    agent,
                    cx,
                    theme,
                    ladder,
                ))
            },
        )
}

fn standing(
    view: &Agents,
    known: &Known,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let agent = known.number;
    let (id, label, toggle) = standing_toggle(agent, known.standing);
    let act = |arm| cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(arm, cx));
    let busy = view.acting.is_some();
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(caption(say!(suspend_stops_it_acting_until), theme))
        .child(
            div()
                .flex()
                .gap(space::SM)
                .flex_wrap()
                .child(
                    design::button(format!("agent-{id}"), label, ladder, theme, act(toggle))
                        .kind(design::Kind::Outline)
                        .enabled(!busy),
                )
                .child(
                    design::button(
                        "agent-revoke",
                        say!(revoke),
                        ladder,
                        theme,
                        act(Arm::Revoke(agent)),
                    )
                    .kind(design::Kind::Outline)
                    .enabled(!busy),
                ),
        )
}

fn key(
    view: &Agents,
    known: &Known,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let number = known.number;
    let busy = view.acting.is_some();
    let add = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.add_key(number, cx));
    let field = Input::new("external-key", &view.external.key, say!(agent_key_request))
        .placeholder(say!(paste_agents_key_request))
        .on_change(
            cx.listener(|view: &mut Agents, _: &view::wire::TextChange, _, cx| {
                if view.external.wrong_key {
                    view.external.wrong_key = false;
                    cx.notify();
                }
            }),
        )
        .on_submit(cx.listener(move |view: &mut Agents, _: &(), _, cx| view.add_key(number, cx)))
        .disabled(busy);
    let keys = known.keys as usize;
    panel("external-keys", theme.surface, theme)
        .gap(space::SM)
        .child(say!(count_of_keys, keys))
        .child(caption(say!(on_agents_machine_sign_key, number), theme))
        .child(design::field(field, ladder, theme))
        .when(view.external.wrong_key, |keys| {
            keys.child(refusal(
                "external-wrong-key",
                say!(not_for_this_agent, agent = number),
                theme,
            ))
        })
        .child(
            div().flex().child(
                design::button("external-add-key", say!(add_key), ladder, theme, add)
                    .kind(design::Kind::Outline)
                    .enabled(!busy),
            ),
        )
}

fn answers(
    view: &Agents,
    agent: u64,
    ownership: &Ownership,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (listing, ownership) = match &view.external.answer {
        Some(Answering::Whole(choice)) => (false, choice),
        _ => (view.external.listing, ownership),
    };
    let listed = listing || matches!(ownership, Ownership::Listed(_));
    let picked = match (listed, ownership) {
        (true, _) => 1,
        (_, Ownership::Anyone) => 2,
        _ => 0,
    };
    let choices = [say!(only_me), say!(specific_people), say!(anyone)];
    let options = choices.into_iter().enumerate().map(|(index, label)| {
        (
            ElementId::Name(format!("external-answers-{index}").into()),
            SharedString::from(label),
        )
    });
    let choose = cx.processor(move |view: &mut Agents, index: usize, _, cx| {
        let choice = match index {
            0 => Some(Ownership::Owner),
            1 => None,
            2 => Some(Ownership::Anyone),
            _ => return,
        };
        view.pick_answers(agent, choice, cx);
    });
    let picker = design::segmented(
        "external-answers",
        say!(who_it_answers),
        ladder,
        theme,
        Some(picked),
        options,
        choose,
    );
    panel("external-whom", theme.surface, theme)
        .gap(space::SM)
        .child(say!(who_it_answers))
        .child(div().flex().child(picker))
        .when(*ownership == Ownership::Anyone, |section| {
            let warning = match listing {
                true => say!(anyone_until_first_addition),
                false => say!(anyone_on_network_can_tell),
            };
            section.child(caption(warning, theme).text_color(theme.warning))
        })
        .when(listed, |section| {
            section.child(people(view, agent, ownership, cx, theme, ladder))
        })
}

fn label(view: &Agents, agent: u64, party: &Party, found: Option<&str>) -> String {
    let number = match party {
        Party::Account(number) => number,
        Party::Program(program) => return say!(program_program, program),
    };
    let account = say!(party_account, number);
    if *number == agent {
        return say!(party_this_agent, party = account);
    }
    let name = found.or_else(|| {
        view.called()
            .names
            .name(&view::accounts::Principal::Account(*number))
    });
    match name.filter(|name| !name.is_empty()) {
        Some(name) => format!("{name} · {number}"),
        None => account,
    }
}

fn people(
    view: &Agents,
    agent: u64,
    ownership: &Ownership,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let busy = view.acting.is_some();
    let mut section = div().flex().flex_col().gap(space::SM);
    if let Ownership::Listed(parties) = ownership {
        for party in parties {
            let id = match party {
                Party::Account(number) => format!("external-remove-account-{number}"),
                Party::Program(program) => format!("external-remove-program-{program}"),
            };
            let removing = matches!(&view.external.answer, Some(Answering::One { party: leaving, answered: false }) if leaving == party);
            let name = label(view, agent, party, None);
            let remove_name = say!(remove_party, party = name);
            let party = party.clone();
            let remove = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.change_answers(
                    agent,
                    Answering::One {
                        party: party.clone(),
                        answered: false,
                    },
                    cx,
                );
            });
            section = section.child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(space::SM)
                    .child(div().flex_1().min_w_0().child(name))
                    .child(
                        design::button(id, say!(remove), ladder, theme, remove)
                            .kind(design::Kind::Quiet)
                            .named(remove_name)
                            .busy(removing)
                            .enabled(!busy),
                    ),
            );
        }
    }
    let changed = cx.listener(
        |view: &mut Agents, change: &view::wire::TextChange, _, cx| view.locate(change, cx),
    );
    let field = Input::new(
        "external-person",
        &view.external.person,
        say!(name_account_number_or_program),
    )
    .placeholder(say!(name_account_number_or_program))
    .disabled(busy)
    .on_change(changed)
    .on_submit(cx.listener(move |view: &mut Agents, _: &(), _, cx| view.add_party(agent, cx)));
    let add =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.add_party(agent, cx));
    let found = view.external.found.as_ref();
    let matched = found.is_some_and(Result::is_ok);
    let adding = matches!(
        &view.external.answer,
        Some(Answering::NarrowedTo(_) | Answering::One { answered: true, .. })
    );
    let result = found.map(|result| match result {
        Ok((party, name)) => {
            caption(label(view, agent, party, Some(name)), theme).into_any_element()
        }
        Err(why) => refusal("external-not-found", why.clone(), theme).into_any_element(),
    });
    section
        .child(caption(say!(add_people_by_name_or), theme))
        .child(design::field(field, ladder, theme))
        .children(result)
        .child(
            div().flex().child(
                design::button("external-add-person", say!(add), ladder, theme, add)
                    .kind(design::Kind::Outline)
                    .busy(adding || view.external.looking())
                    .enabled(!busy && matched),
            ),
        )
}
