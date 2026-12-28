//! Expo `src/account/Agents.tsx`: the Agents pane and its sheets. The pane
//! lists every agent this account manages, then the rows that open the two
//! add sheets (create an agent, add a key to one). An agent's row opens its
//! one sheet, in three modes: its actions, its rename, whom it answers.
//!
//! Reads the account's agents (`view.account`), the open sheet
//! (`view.sheet`) and each form: create, add key, rename, standing, whom it
//! answers. Writes the open sheet (`open_sheet`, `close_sheet`,
//! `open_answers`, `open_rename`, `cancel_rename_agent`) and each op
//! through its submit (`submit_create_agent`, `submit_agent_key`,
//! `submit_rename_agent`, `set_standing`, `pick_ownership`,
//! `submit_listed_person`, `remove_listed_person`).
use identity_contract::{Ownership, Party, Standing};
use view::design::{Kind as ButtonKind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{
    column, mono, muted_icon, name_input, name_line, named, note, problem_of, quiet, refusal,
};
use crate::Settings;
use crate::queries::HARNESS;
use crate::queries::{Agent, Seat};
use crate::state::{Answering, Choice, Sheet};
use crate::ui::shared::{WORDS, ownership_choices};
use crate::words;

const CREATE_NAME: &str = "settings/agents/create/name";
const ANSWERS_DETENTS: [f32; 1] = [0.85];

pub(super) fn pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let Some(Some(Seat::Account(account))) = view.account.ready() else {
        return super::account::account_pane(view, cx, ladder, theme);
    };
    let rows: Vec<_> = view::keyed(&account.agents, |agent| {
        format!("settings/agents/{}", agent.number)
    })
    .map(|(id, agent)| agent_row(view, id, agent, cx, ladder, theme))
    .collect();
    let create = cx.listener(|v: &mut Settings, _: &ClickEvent, window, cx| {
        v.open_sheet(Sheet::CreateAgent, cx);
        window.focus(CREATE_NAME);
    });
    column("settings/agents")
        .child(quiet(
            "settings/agents/help",
            say!(agents_act_as_accounts_you),
            ladder,
            theme,
        ))
        .child(
            design::section_head("settings/agents/list", say!(agents), ladder, theme)
                .child(account.agents.len().to_string()),
        )
        .children(rows)
        .child(design::section_head(
            "settings/agents/add",
            say!(add),
            ladder,
            theme,
        ))
        .child(add_row(
            "settings/agents/create/open",
            "plus",
            say!(connect_external_agent),
            say!(agent_another_machine_runs_with),
            create,
            ladder,
            theme,
        ))
        .into_any_element()
}

fn add_row(
    id: &str,
    glyph: &str,
    title: &str,
    about: &str,
    open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::row(id.to_owned(), ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .focusable()
        .on_click(open)
        .child(design::lead(muted_icon(glyph, ladder, theme)))
        .child(
            design::row_words(design::row_title(title.to_owned(), ladder, theme))
                .child(design::row_caption(about.to_owned(), ladder, theme)),
        )
        .child(design::chevron(ladder, theme))
}

fn agent_row(
    view: &Settings,
    row_id: ElementId,
    agent: &Agent,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let number = agent.number;
    let revoked = agent.standing() == Standing::Revoked;
    let keys = words::account_keys(number, agent.keys);
    let about = match revoked || agent.harnessed().is_some() {
        true => keys,
        false => say!(
            keys_answers_ownership,
            keys,
            ownership = words::answers(&agent.ownership)
        ),
    };
    let tone = if revoked {
        theme.muted
    } else {
        theme.foreground
    };
    let open = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.open_sheet(Sheet::Actions(number), cx)
    });
    let face = design::face(view.accounts.faces().of(agent.number), ladder.avatar, theme);
    design::row(row_id, ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .focusable()
        .on_click(open)
        .child(design::lead(face))
        .child(
            design::row_words(
                design::row_title(agent.name.clone(), ladder, theme).text_color(tone),
            )
            .child(design::row_caption(about, ladder, theme)),
        )
        .children(words::runs_badge(&agent.kind).map(|runs| {
            design::badge(
                format!("settings/agents/{number}/runs"),
                runs,
                ladder,
                theme.muted,
                theme.surface_raised,
            )
        }))
        .child(standing_badge(agent, ladder, theme))
        .child(design::chevron(ladder, theme))
}

fn standing_badge(agent: &Agent, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let standing = agent.standing();
    let (foreground, background) = match standing {
        Standing::Active => (theme.success, theme.success_soft),
        Standing::Suspended => (theme.warning, theme.warning_soft),
        Standing::Revoked => (theme.danger, theme.danger_soft),
    };
    design::badge(
        format!("settings/agents/{}/standing", agent.number),
        design::capital(words::standing(standing)),
        ladder,
        foreground,
        background,
    )
}

pub(super) fn sheet(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let open = view.sheet?;
    let close = cx.listener(|v: &mut Settings, _: &(), _, cx| v.close_sheet(cx));
    let (id, label, body) = match open {
        Sheet::Actions(number) | Sheet::Rename(number) | Sheet::Answers(number) => {
            let agent = view.agent(number)?;
            (
                format!("settings/agents/{number}/sheet"),
                agent.name.clone(),
                agent_sheet(view, agent, open, cx, ladder, theme),
            )
        }
        Sheet::CreateAgent => (
            "settings/agents/create/sheet".to_owned(),
            say!(connect_external_agent).to_owned(),
            create_agent(view, cx, ladder, theme),
        ),
        Sheet::AddKey => (
            "settings/agents/key/sheet".to_owned(),
            say!(add_key_to_agent).to_owned(),
            add_key(view, cx, ladder, theme),
        ),
    };
    let sheet = design::sheet(id, label, ladder, theme).on_dismiss(close);
    let sheet = match open {
        Sheet::Answers(_) => sheet.detents(ANSWERS_DETENTS),
        Sheet::Actions(_) | Sheet::Rename(_) | Sheet::CreateAgent | Sheet::AddKey => sheet,
    };
    Some(sheet.child(body).into_any_element())
}

fn agent_sheet(
    view: &Settings,
    agent: &Agent,
    open: Sheet,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let body = match (agent.standing(), open) {
        (Standing::Revoked, _) => None,
        (_, Sheet::Rename(_)) => rename(view, agent, cx, ladder, theme),
        (_, Sheet::Answers(_)) => Some(answers_form(view, agent, cx, ladder, theme)),
        _ => Some(actions(view, agent, cx, ladder, theme)),
    };
    let number = agent.number;
    let about = format!(
        "{} · {}",
        words::account(number),
        words::standing(agent.standing())
    );
    let face = design::face(
        view.accounts.faces().of(agent.number),
        ladder.avatar_sheet,
        theme,
    );
    let head = design::sheet_head(format!("settings/agents/{number}/head"), theme).child(named(
        face,
        name_line(&agent.name, ladder.body, ladder),
        about,
        ladder,
        theme,
    ));
    let content = div().flex().flex_col().child(head).children(body);
    match open {
        Sheet::Answers(_) => div()
            .id(format!("settings/agents/{number}/scroll"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(content)
            .into_any_element(),
        _ => content.into_any_element(),
    }
}

fn actions(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let number = agent.number;
    let rename = cx.listener(move |v: &mut Settings, _: &ClickEvent, window, cx| {
        v.open_rename(number, cx);
        window.focus(rename_id(number));
    });
    let answers =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.open_answers(number, cx));
    let revoke_op = identity_contract::Op::Revoke { account: number };
    let revoking = view.is_setting(&revoke_op);
    let revoke = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.set_standing(revoke_op.clone(), cx)
    });
    let change = view.reads_files.then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.change_photo(number, cx));
        let label = match view.photo_opening(number) {
            true => say!(opening),
            false => say!(change_photo_ellipsis),
        };
        let id = format!("settings/agents/{number}/photo/change");
        design::sheet_row(id, label, ladder, theme, pressed)
            .icon("camera")
            .busy(view.photo_opening(number))
    });
    let remove = agent.avatar.is_some().then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.remove_photo(number, cx));
        let label = match view.photo_removing(number) {
            true => say!(removing),
            false => say!(remove_photo),
        };
        let id = format!("settings/agents/{number}/photo/remove");
        design::sheet_row(id, label, ladder, theme, pressed)
            .icon("trash")
            .busy(view.photo_removing(number))
    });
    let photo_refused = view
        .photo_stopped(number)
        .and_then(|form| form.problem.as_ref())
        .map(|problem| {
            let why = words::problem_text(problem, "");
            refusal("photo-refused", why, ladder, theme).px(design::space::BLOCK)
        });
    let chain = view.session.chain_id.clone();
    let agent_id = number.to_string();
    let opens = |id: String, label: String, link: Option<String>, glyph: &'static str| {
        link.map(|link| {
            let pressed =
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
            design::sheet_row(id, label, ladder, theme, pressed).icon(glyph)
        })
    };
    if let Some(script) = agent.harnessed() {
        let link = ducklink::mint(&chain, &script.calls, &[agent_id.as_str()]);
        return column(format!("settings/agents/{number}/actions"))
            .children(change)
            .children(remove)
            .children(opens(
                format!("settings/agents/{number}/open"),
                words::open_in(&script.calls),
                link,
                "bot",
            ))
            .children(photo_refused)
            .into_any_element();
    }
    let keyed = cx
        .listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.open_key_for(number, true, cx));
    let key = design::sheet_row(
        format!("settings/agents/{number}/key/open"),
        say!(add_key_ellipsis),
        ladder,
        theme,
        keyed,
    )
    .icon("key-round");
    let unscripted = agent.script().is_none();
    let harness = opens(
        format!("settings/agents/{number}/harness"),
        say!(run_it_on_harness).to_owned(),
        ducklink::mint(&chain, HARNESS, &["create", agent_id.as_str()])
            .filter(|_| unscripted & view.harness.runs()),
        "bot",
    );
    column(format!("settings/agents/{number}/actions"))
        .child(
            design::sheet_row(
                format!("settings/agents/{number}/rename/open"),
                say!(rename),
                ladder,
                theme,
                rename,
            )
            .icon("pencil"),
        )
        .children(change)
        .children(remove)
        .child(key)
        .children(harness)
        .child(
            design::sheet_row(
                format!("settings/agents/{number}/answers/open"),
                say!(who_it_answers),
                ladder,
                theme,
                answers,
            )
            .icon("users")
            .hint(view.choice(agent).label().to_owned()),
        )
        .child(standing_row(view, agent, cx, ladder, theme))
        .child(
            design::sheet_row(
                format!("settings/agents/{number}/revoke"),
                [say!(revoke), say!(working)][usize::from(revoking)],
                ladder,
                theme,
                revoke,
            )
            .icon("x")
            .hint(say!(final_in_text))
            .danger()
            .busy(revoking),
        )
        .children(view.agent_standing.problem.as_ref().map(|problem| {
            let why = words::problem_text(problem, "");
            refusal("standing-refused", why, ladder, theme).px(design::space::BLOCK)
        }))
        .children(photo_refused)
        .into_any_element()
}

fn rename_id(number: u64) -> String {
    format!("settings/agents/{number}/name")
}

fn standing_row(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let (slug, word, op) = agent.standing_toggle();
    let setting = view.is_setting(&op);
    let glyph = match agent.standing() {
        Standing::Suspended => "play",
        Standing::Active | Standing::Revoked => "clock",
    };
    let press =
        cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.set_standing(op.clone(), cx));
    design::sheet_row(
        format!("settings/agents/{}/{slug}", agent.number),
        [word, say!(working)][usize::from(setting)],
        ladder,
        theme,
        press,
    )
    .icon(glyph)
    .busy(setting)
}

fn rename(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let number = agent.number;
    let form = view.rename_agent.get(&number)?;
    let label = words::rename_field(&agent.name);
    let problem = problem_of(form, words::RENAME.empty.said());
    let input = name_input(
        rename_id(number),
        form,
        label.clone(),
        words::RENAME.prompt.said(),
    );
    let save = cx
        .listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.submit_rename_agent(number, cx));
    let cancel = cx
        .listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.cancel_rename_agent(number, cx));
    let form = column(format!("settings/agents/{number}/rename/form"))
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(
            design::field(input, ladder, theme)
                .label(label)
                .when_some(problem, design::Field::problem),
        )
        .child(verbs(
            &format!("settings/agents/{number}/rename"),
            [words::RENAME.verb.said(), words::RENAME.busy.said()],
            form.busy(),
            save,
            cancel,
            ladder,
            theme,
        ));
    Some(form.into_any_element())
}

fn answers_form(
    view: &Settings,
    agent: &Agent,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let number = agent.number;
    let answering = view.answering.get(&number);
    let refused = answering.and_then(|answering| problem_of(&answering.pick, ""));
    let shown = view.choice(agent);
    let chooses = answering.is_some_and(Answering::chooses);
    let people = match (shown, answering) {
        (Choice::Specific, Some(answering)) => {
            Some(people(view, agent, answering, cx, ladder, theme))
        }
        _ => None,
    };
    let done = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.open_sheet(Sheet::Actions(number), cx)
    });
    let saving = match chooses {
        true => format!(" · {}", say!(saving)),
        false => String::new(),
    };
    column(format!("settings/agents/{number}/answering"))
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .pb(design::space::BLOCK)
        .child({
            let said = format!("{}{saving}", say!(who_it_answers));
            let line = note(said, theme.muted, ladder).id("answering-note");
            match chooses {
                true => design::spinner_after(line, theme),
                false => line,
            }
        })
        .child(ownership_choices(agent, shown, cx, ladder, theme))
        .when(view.whom(agent) == &Ownership::Anyone, |block| {
            block.child(note(
                say!(anyone_on_network_can_tell),
                theme.warning,
                ladder,
            ))
        })
        .children(refused.map(|why| refusal("answers-refused", why, ladder, theme)))
        .children(people)
        .child(
            div().flex().child(
                design::button(
                    format!("settings/agents/{number}/answers/done"),
                    say!(done),
                    ladder,
                    theme,
                    done,
                )
                .kind(ButtonKind::Quiet)
                .flush(),
            ),
        )
        .into_any_element()
}

fn people(
    view: &Settings,
    agent: &Agent,
    answering: &Answering,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let adds = answering.adds();
    let form = &answering.form;
    let problem = problem_of(form, words::ADD_PERSON.empty.said());
    let number = agent.number;
    let listed = agent.ownership.listed();
    let label = words::person_field(&agent.name);
    let input = name_input(
        format!("settings/agents/{number}/answers/name"),
        form,
        label.clone(),
        words::ADD_PERSON.prompt.said(),
    );
    let add = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.submit_listed_person(number, cx)
    });
    column(format!("settings/agents/{number}/answers/people"))
        .gap(design::space::SM)
        .children(
            view::keyed(listed.iter(), |party| {
                format!(
                    "settings/agents/{number}/answers/{}",
                    words::party_id(party)
                )
            })
            .map(|(row_id, party)| {
                person_row(view, agent, answering, (row_id, party), cx, ladder, theme)
            }),
        )
        .when(listed.is_empty(), |people| {
            people.child(note(say!(add_people_by_name_or), theme.muted, ladder))
        })
        .child(
            design::field(input, ladder, theme)
                .label(label)
                .when_some(problem, design::Field::problem),
        )
        .child(
            div().flex().child(
                design::button(
                    format!("settings/agents/{number}/answers/add"),
                    [words::ADD_PERSON.verb.said(), words::ADD_PERSON.busy.said()]
                        [usize::from(adds)],
                    ladder,
                    theme,
                    add,
                )
                .kind(ButtonKind::Outline)
                .turns([words::ADD_PERSON.verb.said(), words::ADD_PERSON.busy.said()])
                .busy(adds)
                .enabled(!view.writing() | adds),
            ),
        )
}

fn person_row(
    view: &Settings,
    agent: &Agent,
    answering: &Answering,
    (row_id, party): (ElementId, &Party),
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let number = agent.number;
    let removes = answering.removes(party);
    let name = words::party_name(party, view.accounts.names());
    let id = words::party_id(party);
    let removed = party.clone();
    let remove = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.remove_listed_person(number, &removed, cx)
    });
    design::wraps(div(), ladder)
        .id(row_id)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            design::room(div(), WORDS)
                .flex()
                .flex_col()
                .child(div().text_type(ladder.body).child(name.clone()))
                .child(mono(words::listed(party, number), ladder, theme)),
        )
        .child(
            design::button(
                format!("settings/agents/{number}/answers/{id}/remove"),
                [say!(remove), say!(removing)][usize::from(removes)],
                ladder,
                theme,
                remove,
            )
            .turns([say!(remove), say!(removing)])
            .named(words::acts_on(say!(remove), &name))
            .kind(ButtonKind::Quiet)
            .small()
            .busy(removes)
            .enabled(!view.writing() | removes),
        )
}

fn create_agent(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let form = &view.create_agent;
    let problem = problem_of(form, words::CREATE_AGENT.empty.said());
    let input = name_input(
        CREATE_NAME,
        form,
        say!(agent_name),
        words::CREATE_AGENT.prompt.said(),
    )
    .on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.submit_create_agent(cx)));
    let create = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_create_agent(cx));
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.close_sheet(cx));
    add_sheet(
        "settings/agents/create",
        say!(connect_external_agent),
        design::field(input, ladder, theme)
            .label(say!(agent_name))
            .when_some(problem, design::Field::problem),
        verbs(
            "settings/agents/create",
            [
                words::CREATE_AGENT.verb.said(),
                words::CREATE_AGENT.busy.said(),
            ],
            form.busy(),
            create,
            cancel,
            ladder,
            theme,
        ),
        ladder,
        theme,
    )
}

fn add_key(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let form = &view.agent_key;
    let request = Textarea::new(
        "settings/agents/key/request",
        &form.text,
        say!(agent_key_request),
    )
    .placeholder(words::ADD_KEY.prompt.said())
    .read_only(form.busy());
    let add = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_agent_key(cx));
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.close_sheet(cx));
    add_sheet(
        "settings/agents/key",
        say!(add_key_to_agent),
        design::field(request, ladder, theme)
            .mono()
            .label(say!(agent_key_request))
            .caption(view.key_for.map_or_else(
                || say!(paste_key_request_agents_device).to_owned(),
                |(n, made)| words::key_for(n, made),
            ))
            .when_some(
                problem_of(form, words::ADD_KEY.empty.said()),
                design::Field::problem,
            ),
        verbs(
            "settings/agents/key",
            [words::ADD_KEY.verb.said(), words::ADD_KEY.busy.said()],
            form.busy(),
            add,
            cancel,
            ladder,
            theme,
        ),
        ladder,
        theme,
    )
}

fn add_sheet(
    id: &str,
    title: &str,
    field: impl IntoElement,
    verbs: Div,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .child(design::sheet_title(
            format!("{id}/head"),
            title.to_owned(),
            ladder,
            theme,
        ))
        .child(
            column(format!("{id}/form"))
                .gap(design::space::LG)
                .p(design::space::BLOCK)
                .child(field)
                .child(verbs),
        )
        .into_any_element()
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
        .kind(ButtonKind::Quiet),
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
