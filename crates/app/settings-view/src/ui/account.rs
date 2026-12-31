//! The Account and Agents panes: who the seated key is and its keys, the
//! form that gives a bare key an account, and a person's agents with what
//! their manager does to them.
use super::*;
use crate::queries::{Account, Agent, Deed};
use crate::state::{AgentPick, Answering, Choice};
use crate::ui::photo::Presses;
use identity_role::{Ownership, Standing};
use view::design::Ladder;
use view::faces::Wearer;

pub(super) fn account(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match &*view.account {
        Loadable::Ready(Some(Seat::Bare(key))) | Loadable::Reloading(Some(Seat::Bare(key)), _) => {
            column("settings/account/data")
                .gap_0()
                .child(who(
                    say!(unregistered_key),
                    say!(no_account_yet),
                    Wearer::unknown(),
                    None,
                    theme,
                ))
                .child(group("settings/keys", say!(keys), Some(1), theme))
                .child(super::keys::row(
                    view,
                    say!(host_key).into(),
                    key,
                    super::keys::Stands::Alone,
                    cx,
                    ladder,
                    theme,
                ))
                .child(create_account(view, cx, theme, ladder))
                .into_any_element()
        }
        Loadable::Ready(Some(Seat::Stopped(stopped)))
        | Loadable::Reloading(Some(Seat::Stopped(stopped)), _) => {
            let wearer = view.accounts.faces().of(stopped.number);
            column("settings/account/data")
                .gap_0()
                .child(who(&stopped.name, say!(key_of_agent), wearer, None, theme))
                .child(group("settings/keys", say!(keys), Some(1), theme))
                .child(super::keys::row(
                    view,
                    say!(host_key).into(),
                    &stopped.key,
                    super::keys::Stands::Alone,
                    cx,
                    ladder,
                    theme,
                ))
                .child(
                    secondary("settings/account/note", &stopped.note, theme).pt(design::space::MD),
                )
                .into_any_element()
        }
        Loadable::Ready(Some(Seat::Account(account)))
        | Loadable::Reloading(Some(Seat::Account(account)), _) => {
            let about = words::about(account.number, &account.kind);
            let keys = super::keys::rows(view, &account.keys, cx, ladder, theme);
            let wearer = view.accounts.faces().of(account.number);
            let has_picture = account.avatar.is_some();
            let presses =
                super::photo::presses(view, account.number, has_picture, cx, ladder, theme);
            column("settings/account/data")
                .gap_0()
                .child(who(&account.name, &about, wearer, Some(presses), theme))
                .child(keys_head(view, account.keys.len(), theme))
                .children(keys)
                .children(add_device_help(view, theme))
                .children(super::trust::sections(view, account, cx, ladder, theme))
                .into_any_element()
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
            "settings/account/empty",
            "user-round",
            say!(no_account),
            say!(reading_takes_no_account),
            ladder,
            theme,
        )
        .p_0()
        .into_any_element(),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.read_account(cx));
            design::refused(
                "settings/account",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "settings/account/loading";
            let account = design::coming(id, words::READING, ladder, theme).inset();
            let account = account.head(design::Lead::Face);
            let account = account.rows(design::Lead::Icon, design::placeholder::ROWS);
            account.build().into_any_element()
        }
    }
}

fn keys_head(view: &Settings, count: usize, theme: &Theme) -> Stateful<Div> {
    let ladder = &design::POINTER;
    let heading = design::room(div(), shared::WORDS)
        .id("settings/keys")
        .flex()
        .items_baseline()
        .gap(design::space::SM)
        .role(Role::Heading)
        .aria_level(2)
        .child(design::row_title(say!(keys), ladder, theme))
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(count.to_string()),
        );
    let add = (view.shows_add_device == Some(true)).then(|| {
        let open = |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            cx.host()
                .notify::<view::methods::HostShow>(view::methods::Place::AddDevice)
        };
        design::button(
            "settings/keys/add-device",
            say!(add_device),
            &design::POINTER,
            theme,
            open,
        )
    });
    div()
        .id("settings/keys/head")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .pt(design::space::XL)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(heading)
        .children(add)
}

fn add_device_help(view: &Settings, theme: &Theme) -> Option<Stateful<Div>> {
    let help = secondary(
        "settings/keys/help",
        say!(add_device_from_account_menu),
        theme,
    );
    (view.shows_add_device == Some(false)).then(|| help.pt(design::space::MD))
}

fn who(
    name: &str,
    about: &str,
    wearer: Wearer,
    presses: Option<Presses>,
    theme: &Theme,
) -> Stateful<Div> {
    let (buttons, refused) = presses.map_or((None, None), |presses| {
        (Some(presses.buttons), presses.refused)
    });
    div()
        .id("settings/who")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::LG)
        .pb(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(
            design::face(wearer, design::size::AVATAR_LG, theme)
                .border_1()
                .border_color(theme.border),
        )
        .child(
            design::room(div(), shared::WORDS)
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(
                    div()
                        .id("settings/who/name")
                        .text_type(design::POINTER.body)
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.to_owned()),
                )
                .child(design::row_caption(
                    about.to_owned(),
                    &design::POINTER,
                    theme,
                )),
        )
        .children(buttons)
        .children(refused.map(|refused| refused.w_full()))
}

fn create_account(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let form = &view.create_account;
    let pressed =
        cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_create_account(cx));
    let mut name = field(
        "settings/account/create/name",
        words::CREATE_ACCOUNT.prompt.said(),
        say!(account_name),
        form,
        theme,
    );
    if !form.busy() {
        name = name
            .on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.submit_create_account(cx)));
    }
    let control = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(name)
        .child(submit(
            "settings/account/create/submit",
            words::CREATE_ACCOUNT.verb.said(),
            words::CREATE_ACCOUNT.busy.said(),
            form.busy(),
            design::Kind::Primary,
            theme,
            pressed,
        ));
    column("settings/account/create")
        .gap_0()
        .child(design::setting_row(
            "settings/account/create/row",
            say!(create_an_account),
            say!(your_key_isnt_linked_to),
            control,
            ladder,
            theme,
        ))
        .children(problem(
            "account/create",
            form,
            words::CREATE_ACCOUNT.empty.said(),
            theme,
        ))
        .into_any_element()
}

pub(super) fn agents_pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match view.account.ready() {
        Some(Some(Seat::Account(account))) => agents(view, account, cx, theme, ladder),
        _ => self::account(view, cx, theme, ladder),
    }
}

const LIST_LEAST: view::Rems = design::rem(220.);
const DETAIL_LEAST: view::Rems = design::rem(300.);

fn has_room_beside(cx: &App) -> bool {
    let around = design::widths::COLUMN + design::space::BLOCK + design::space::BLOCK;
    let wants = (around + LIST_LEAST + DETAIL_LEAST).to_pixels(cx.rem_size());
    cx.measure(move |size| size.width >= wants)
}

fn agents(
    view: &Settings,
    account: &Account,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let create = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_create_agent(cx));
    let add = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_agent_key(cx));
    let picked = match view.agent {
        AgentPick::First => account.agents.first(),
        AgentPick::Agent(number) => {
            let is_new = view.key_for == Some((number, true));
            let listed = (account.agents.iter()).find(|agent| agent.number == number);
            listed.or(account.agents.first().filter(|_| !is_new))
        }
        AgentPick::Connect => None,
    };
    let create_control = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(field(
            "settings/agents/create/name",
            words::CREATE_AGENT.prompt.said(),
            say!(agent_name),
            &view.create_agent,
            theme,
        ))
        .child(submit(
            "settings/agents/create/submit",
            words::CREATE_AGENT.verb.said(),
            words::CREATE_AGENT.busy.said(),
            view.create_agent.busy(),
            design::Kind::Outline,
            theme,
            create,
        ));
    let key_control = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(field(
            "settings/agents/key/request",
            words::ADD_KEY.prompt.said(),
            say!(agent_key_request),
            &view.agent_key,
            theme,
        ))
        .child(submit(
            "settings/agents/key/submit",
            words::ADD_KEY.verb.said(),
            words::ADD_KEY.busy.said(),
            view.agent_key.busy(),
            design::Kind::Outline,
            theme,
            add,
        ));
    let connect = design::section(theme)
        .id("settings/agents/add")
        .child(design::setting_row(
            "settings/agents/create",
            say!(connect_external_agent),
            say!(agent_another_machine_runs_with),
            create_control,
            ladder,
            theme,
        ))
        .children(problem(
            "agents/create",
            &view.create_agent,
            words::CREATE_AGENT.empty.said(),
            theme,
        ));
    let keys = design::section(theme)
        .id("settings/agents/keys")
        .child(design::setting_row(
            "settings/agents/key",
            say!(add_key_to_agent),
            view.key_for.map_or_else(
                || say!(paste_key_request_agents_device).to_owned(),
                |(n, made)| words::key_for(n, made),
            ),
            key_control,
            ladder,
            theme,
        ))
        .children(problem(
            "agents/key",
            &view.agent_key,
            words::ADD_KEY.empty.said(),
            theme,
        ));
    let detail = match picked {
        Some(agent) => {
            let id = ElementId::Name(format!("settings/agents/{}", agent.number).into());
            let external = agent.run_here().is_none();
            div()
                .flex()
                .flex_col()
                .child(self::agent(view, id, agent, cx, theme, ladder))
                .when(external, |detail| detail.child(keys))
        }
        None => div().flex().flex_col().child(connect),
    };
    let detail = div().id("settings/agents/detail").child(detail);
    let (within, beside) = match has_room_beside(cx) {
        true => (None, Some(detail)),
        false => (Some(detail), None),
    };
    let picked = picked.map(|agent| agent.number);
    let list = agent_list(view, account, picked, within, cx, theme, ladder);
    column("settings/agents")
        .gap_0()
        .child(
            secondary(
                "settings/agents/help",
                say!(agents_act_as_accounts_you),
                theme,
            )
            .pb(design::space::MD),
        )
        .child(
            div()
                .flex()
                .items_start()
                .border_t_1()
                .border_color(theme.border)
                .child(list)
                .children(beside.map(|detail| {
                    design::room(detail, design::widths::DETAIL).min_w(DETAIL_LEAST)
                })),
        )
        .children(problem("agents/standing", &view.agent_standing, "", theme))
        .into_any_element()
}

fn agent(
    view: &Settings,
    row_id: ElementId,
    agent: &Agent,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let number = agent.number;
    let standing = agent.standing();
    let revoked = standing == Standing::Revoked;
    let label = words::standing(standing);
    let (foreground, background) = match standing {
        Standing::Active => (theme.success, theme.success_soft),
        Standing::Suspended => (theme.warning, theme.warning_soft),
        Standing::Revoked => (theme.muted, theme.surface_raised),
    };
    let renaming = view.renames.get(&number);
    let editing = renaming.is_some() && !revoked;
    let name: AnyElement = match renaming.filter(|_| !revoked) {
        Some(form) => {
            let submitted =
                cx.listener(move |v: &mut Settings, _: &(), _, cx| v.submit_rename(number, cx));
            let input = field(
                &format!("settings/agents/{number}/name"),
                &words::rename_field(&agent.name),
                words::RENAME.prompt.said(),
                form,
                theme,
            );
            match form.busy() {
                true => input.into_any_element(),
                false => input.on_submit(submitted).into_any_element(),
            }
        }
        None => div()
            .id(format!("settings/agents/{number}/label"))
            .role(Role::Heading)
            .aria_level(2)
            .font_weight(FontWeight::MEDIUM)
            .child(agent.name.clone())
            .into_any_element(),
    };
    let badges = div()
        .flex()
        .flex_none()
        .gap(design::space::SM)
        .child(design::badge(
            format!("settings/agents/{number}/standing"),
            design::capital(label),
            ladder,
            foreground,
            background,
        ))
        .children(words::runs_badge(&agent.kind).map(|runs| {
            design::badge(
                format!("settings/agents/{number}/runs"),
                runs,
                ladder,
                theme.muted,
                theme.surface_raised,
            )
        }));
    let body = design::room(div(), design::rem(200.))
        .flex()
        .flex_col()
        .gap(design::space::HAIR)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(design::space::SM)
                .gap_y(design::space::XS)
                .child(name)
                .children((!editing).then_some(badges)),
        )
        .child(
            design::row_caption(words::account_keys(number, agent.keys), ladder, theme)
                .id(format!("settings/agents/{number}/about")),
        );
    let face = design::face(
        view.accounts.faces().of(agent.number),
        design::size::AVATAR,
        theme,
    );
    let row = div()
        .id(row_id)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::LG)
        .py(design::space::MD)
        .child(face.font_weight(FontWeight::SEMIBOLD))
        .child(body.when(revoked, |body| body.opacity(0.6)))
        .when(!revoked, |row| {
            row.child(actions(view, agent, renaming, cx, theme))
        });
    let renamed = renaming.and_then(|form| {
        problem(
            &format!("agents/{number}/rename"),
            form,
            words::RENAME.empty.said(),
            theme,
        )
    });
    let photo_refused = view
        .photo_stopped(number)
        .and_then(|form| problem(&format!("agents/{number}/photo"), form, "", theme));
    let external = agent.run_here().is_none();
    let answers = (!revoked && external).then(|| answers(view, agent, cx, theme, ladder));
    let standing_section =
        (!revoked && external).then(|| self::standing_section(view, agent, cx, theme, ladder));
    div()
        .id(format!("settings/agents/{number}/card"))
        .flex()
        .flex_col()
        .child(
            design::section(theme)
                .child(row)
                .children(renamed)
                .children(photo_refused),
        )
        .children(answers.map(|answers| design::section(theme).child(answers)))
        .children(standing_section)
        .into_any_element()
}

fn answers(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let number = agent.number;
    let answering = view.answering.get(&number);
    let chooses = answering.is_some_and(Answering::chooses);
    let shown = view.choice(agent);
    let choices = shared::ownership_choices(agent, shown, cx, ladder, theme);
    let open_to_anyone = view.whom(agent) == &Ownership::Anyone;
    let specific = shown == Choice::Specific;
    let picker = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::LG)
        .child(secondary(
            format!("settings/agents/{number}/answers/label"),
            say!(who_it_answers),
            theme,
        ))
        .child(choices)
        .when(chooses, |line| {
            line.child(design::under_way(
                format!("settings/agents/{number}/answers/saving"),
                say!(saving),
                theme,
            ))
        });
    let people = specific.then(|| people(view, agent, answering, cx, theme, ladder));
    let refused = answering.and_then(|answering| {
        problem(
            &format!("agents/{number}/answers"),
            answering.stopped(),
            words::ADD_PERSON.empty.said(),
            theme,
        )
    });
    div()
        .id(format!("settings/agents/{number}/answering"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(picker)
        .when(open_to_anyone, |block| {
            block.child(
                secondary(
                    format!("settings/agents/{number}/answers/warning"),
                    say!(anyone_on_network_can_tell),
                    theme,
                )
                .text_color(theme.warning),
            )
        })
        .children(people)
        .children(refused)
}

fn people(
    view: &Settings,
    agent: &Agent,
    answering: Option<&Answering>,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let number = agent.number;
    let busy = answering.is_some_and(Answering::busy);
    let adds = answering.is_some_and(Answering::adds);
    let listed = agent.ownership.listed();
    let rows: Vec<Stateful<Div>> = view::keyed(listed.iter(), |party| {
        format!(
            "settings/agents/{number}/answers/{}",
            words::party_id(party)
        )
    })
    .map(|(row_id, party)| {
        let name = words::party_name(party, view.accounts.names());
        let id = words::party_id(party);
        let removed = party.clone();
        let removes = answering.is_some_and(|answering| answering.removes(party));
        let remove = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.remove_listed_person(number, &removed, cx)
        });
        div()
            .id(row_id)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::LG)
            .child(
                design::wraps(design::room(div(), shared::WORDS), ladder)
                    .flex()
                    .items_baseline()
                    .gap(design::space::SM)
                    .child(div().child(name.clone()))
                    .child(
                        design::mono(words::listed(party, number))
                            .text_type(design::text::SECONDARY)
                            .text_color(theme.muted),
                    ),
            )
            .child(
                submits(
                    &format!("settings/agents/{number}/answers/{id}/remove"),
                    [say!(remove), say!(removing)],
                    removes,
                    design::Kind::Outline,
                    theme,
                    remove,
                )
                .enabled(!busy | removes)
                .named(words::acts_on(say!(remove), &name)),
            )
    })
    .collect();
    let empty = listed.is_empty().then(|| {
        secondary(
            format!("settings/agents/{number}/answers/none"),
            say!(add_people_by_name_or),
            theme,
        )
    });
    let add = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.submit_listed_person(number, cx)
    });
    let add_id = format!("settings/agents/{number}/answers/add");
    let adding = match answering {
        Some(answering) => {
            let submitted = cx.listener(move |v: &mut Settings, _: &(), _, cx| {
                v.submit_listed_person(number, cx)
            });
            let pending = answering.lookup.pending();
            let changed = cx.listener(
                move |v: &mut Settings, change: &view::wire::TextChange, _, cx| {
                    v.person_typed(number, change, cx)
                },
            );
            let input = field(
                &format!("settings/agents/{number}/answers/name"),
                &words::person_field(&agent.name),
                words::ADD_PERSON.prompt.said(),
                &answering.form,
                theme,
            )
            .on_change(changed)
            .disabled(busy);
            let input = match busy {
                true => input.into_any_element(),
                false => input.on_submit(submitted).into_any_element(),
            };
            div()
                .flex()
                .flex_wrap()
                .gap(design::space::SM)
                .child(input)
                .child(
                    submits(
                        &add_id,
                        [words::ADD_PERSON.verb.said(), words::ADD_PERSON.busy.said()],
                        adds,
                        design::Kind::Outline,
                        theme,
                        add,
                    )
                    .enabled((!busy | adds) & !pending),
                )
        }
        None => div().flex().child(submit(
            &add_id,
            say!(add_someone),
            words::ADD_PERSON.busy.said(),
            adds,
            design::Kind::Outline,
            theme,
            add,
        )),
    };
    div()
        .id(format!("settings/agents/{number}/answers/people"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children(rows)
        .children(empty)
        .child(adding)
}

fn actions(
    view: &Settings,
    agent: &Agent,
    renaming: Option<&Form>,
    cx: &mut Context<Settings>,
    theme: &Theme,
) -> AnyElement {
    let number = agent.number;
    let open = renaming.is_some();
    let renamed = cx.listener(
        move |v: &mut Settings, _: &ClickEvent, window, cx| match open {
            true => v.submit_rename(number, cx),
            false => {
                v.begin_rename(number, cx);
                window.focus(format!("settings/agents/{number}/name"));
            }
        },
    );
    let cancel = cx.listener(move |v: &mut Settings, _: &ClickEvent, window, cx| {
        v.cancel_rename(number, cx);
        window.focus(format!("settings/agents/{number}/rename"));
    });
    let change = view.reads_files.then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.change_photo(number, cx));
        submit(
            &format!("settings/agents/{number}/photo/change"),
            say!(change_photo_ellipsis),
            say!(opening),
            view.photo_opening(number),
            design::Kind::Outline,
            theme,
            pressed,
        )
    });
    let remove = agent.avatar.is_some().then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.remove_photo(number, cx));
        submit(
            &format!("settings/agents/{number}/photo/remove"),
            say!(remove_photo),
            say!(removing),
            view.photo_removing(number),
            design::Kind::Outline,
            theme,
            pressed,
        )
    });
    let chain = view.session.chain_id.clone();
    let opens = move |id: String, label: String, link: Option<String>| {
        link.map(|link| design::open_button(id, label, link, &design::POINTER, theme))
    };
    if let Some(script) = agent.run_here() {
        let agent_id = number.to_string();
        let link = ducklink::mint(&chain, &script.calls, &[agent_id.as_str()]);
        return div()
            .id(format!("settings/agents/{number}/actions"))
            .flex()
            .flex_none()
            .flex_wrap()
            .max_w_full()
            .items_center()
            .gap(design::space::SM)
            .children(change)
            .children(remove)
            .children(opens(
                format!("settings/agents/{number}/open"),
                say!(open_its_page).to_owned(),
                link,
            ))
            .into_any_element();
    }
    let unscripted = agent.script().is_none();
    let offered = view.takes_on(number).filter(|_| unscripted);
    let run = offered.and_then(|(label, link)| {
        opens(format!("settings/agents/{number}/run"), label, Some(link))
    });
    let keyed = cx.listener(move |v: &mut Settings, _: &ClickEvent, window, cx| {
        v.open_key_for(number, false, cx);
        window.focus("settings/agents/key/request");
    });
    let key = design::button(
        format!("settings/agents/{number}/key/open"),
        say!(add_key_ellipsis),
        &design::POINTER,
        theme,
        keyed,
    );
    div()
        .id(format!("settings/agents/{number}/actions"))
        .flex()
        .flex_none()
        .flex_wrap()
        .max_w_full()
        .items_center()
        .gap(design::space::SM)
        .child(submit(
            &format!("settings/agents/{number}/rename"),
            if renaming.is_some() {
                words::RENAME.verb.said()
            } else {
                say!(rename)
            },
            words::RENAME.busy.said(),
            renaming.is_some_and(|form| form.busy()),
            design::Kind::Outline,
            theme,
            renamed,
        ))
        .when(renaming.is_some_and(|form| !form.busy()), |row| {
            row.child(
                design::button(
                    format!("settings/agents/{number}/rename-cancel"),
                    say!(cancel),
                    &design::POINTER,
                    theme,
                    cancel,
                )
                .kind(design::Kind::Quiet),
            )
        })
        .children(change)
        .children(remove)
        .child(key)
        .children(run)
        .into_any_element()
}

// The agents, and what is picked of them: beside the list where there is room, else `within` it,
// under the row that was pressed.
fn agent_list(
    view: &Settings,
    account: &Account,
    picked: Option<u64>,
    mut within: Option<Stateful<Div>>,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let mut list = div()
        .id("settings/agents/list")
        .flex()
        .flex_col()
        .map(|list| match within {
            Some(_) => list.w_full(),
            None => list
                .w(design::widths::SIDE)
                .min_w(LIST_LEAST)
                .border_r_1()
                .border_color(theme.border),
        })
        .child(
            design::section_head(
                "settings/agents/list-head",
                say!(your_agents),
                ladder,
                theme,
            )
            .child(account.agents.len().to_string()),
        );
    for agent in &account.agents {
        let number = agent.number;
        let standing = agent.standing();
        let (foreground, background) = standing_tone(standing, theme);
        let pick = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.pick_agent(AgentPick::Agent(number), cx)
        });
        let face = design::face(
            view.accounts.faces().of(agent.number),
            design::size::AVATAR_SM,
            theme,
        );
        let keys = words::account_keys(number, agent.keys);
        let said = format!("{}, {keys}, {}", agent.name, words::standing(standing));
        let named = design::row_words(design::row_title(agent.name.clone(), ladder, theme))
            .child(design::row_caption(keys, ladder, theme));
        let row = pick_row(
            format!("settings/agents/{number}/row"),
            picked == Some(number),
            ladder,
            theme,
        );
        list = list.child(
            design::wraps(row, ladder)
                .aria_label(said)
                .on_click(pick)
                .child(face)
                .child(named)
                .child(design::badge(
                    format!("settings/agents/{number}/row-standing"),
                    design::capital(words::standing(standing)),
                    ladder,
                    foreground,
                    background,
                )),
        );
        if picked == Some(number) {
            list = list.children(within.take());
        }
    }
    let connect =
        cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.pick_agent(AgentPick::Connect, cx));
    list.child(
        pick_row(
            "settings/agents/connect-row".to_owned(),
            picked.is_none(),
            ladder,
            theme,
        )
        .on_click(connect)
        .child(design::row_words(design::row_title(
            say!(connect_external_agent),
            ladder,
            theme,
        )))
        .child(design::chevron(ladder, theme)),
    )
    .children(within)
}

fn pick_row(id: String, picked: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let theme = *theme;
    design::row(ElementId::Name(id.into()), ladder, &theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .focusable()
        .when(!ladder.touch, |row| row.aria_toggled(picked.into()))
        .when(picked, |row| row.bg(theme.surface_raised))
        .when(!picked, |row| {
            row.hover(move |style| style.bg(theme.surface))
        })
}

fn standing_tone(standing: Standing, theme: &Theme) -> (Hsla, Hsla) {
    match standing {
        Standing::Active => (theme.success, theme.success_soft),
        Standing::Suspended => (theme.warning, theme.warning_soft),
        Standing::Revoked => (theme.muted, theme.surface_raised),
    }
}

fn standing_section(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let number = agent.number;
    let toggle = agent.toggle();
    let toggling = view.is_setting(number, toggle);
    let revoking = view.is_setting(number, Deed::Revoke);
    let toggled = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.set_standing(number, toggle, cx)
    });
    let revoke = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.set_standing(number, Deed::Revoke, cx)
    });
    let rests = !view.agent_standing.busy();
    let buttons = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(
            submits(
                &format!("settings/agents/{number}/{}", toggle.slug()),
                [words::deed(toggle), say!(working)],
                toggling,
                design::Kind::Outline,
                theme,
                toggled,
            )
            .enabled(rests | toggling),
        )
        .child(
            submits(
                &format!("settings/agents/{number}/revoke"),
                [say!(revoke), say!(working)],
                revoking,
                design::Kind::Danger,
                theme,
                revoke,
            )
            .enabled(rests | revoking),
        );
    design::section(theme)
        .child(design::section_bar(
            design::row_title(say!(standing), ladder, theme),
            buttons,
        ))
        .child(design::quiet(say!(suspend_stops_it_acting_until), theme))
}
