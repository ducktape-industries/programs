//! One agent: who it is and what it is doing, where to talk to it, its conversations, and its
//! setup as rows that each open a page of it (the model's edits the front matter); the writes on
//! it open as a sheet from the title row, taking it back asking a second press there.
use harness_contract::{AgentSetup, Place};
use view::design::{Ladder, Presses, Rows, space};
use view::prelude::*;
use view::{FontWeight, Memo, Stateful};

use super::parts::{actions, badged, fact, glyph, notice, opening_row, opens, scroller, section};
use crate::detail::Session;
use crate::policies::{CLAIM, CLAIM_HINT};
use crate::read::{Card, Detail, room_of};
use crate::setup::Press;
use crate::ui::setup::editor;
use crate::ui::{
    agent_gone, agent_to_come, bound_badge, closed_badge, current_badge, is_said_by_its_day,
    sessions_more, sessions_toggle, state_badge,
};
use crate::usage::Tab;
use crate::walked::List;
use crate::words::{
    Called, PROBLEM_CAPTION, agent_sentence, answers, compacts_line, file_link, lower, may_change,
    model_more, no_node_words, no_sessions, prompt, prompt_words, reach, read_at, removes, renames,
    revokes, thinking_words, tools_words, window_words,
};
use crate::words::{configured_words, listen_words, runs_here, server_tools_words, serving_of};
use crate::{Agents, Arm, Part, Screen, Sheet, State, agent_state, standing_toggle};

const PAGE: &str = "agent-page";
const PART: &str = "part-page";
const HEAD: &str = "agent-head";
const SESSIONS: &str = "agent-sessions-listed";

pub(super) fn page(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(PAGE, move |view, _, cx| {
        drawn(view, agent, cx, &theme, &ladder)
    });
    page.into_any_element()
}

fn drawn(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Page {
    let name = view.agent_name(agent);
    let read = view.detail();
    let detail = read.data.ready();
    let mut page = super::page(PAGE, name, view, cx, theme, ladder).goes_on(super::name_key(agent));
    if let Some(setup) = detail.and_then(|detail| detail.setup.as_ref()) {
        page = page.caption(format!(
            "account {agent} · managed by {}",
            view.called().name(setup.manager)
        ));
    }
    if detail.is_some_and(|detail| offers(view, detail)) {
        page = page.trailing(actions("agent-actions", Sheet::Agent, cx, theme, ladder));
    }
    let body = agent_to_come(view, cx, theme, ladder)
        .unwrap_or_else(|| read_through(view, agent, cx, theme, ladder));
    page.child(scroller("agent-scroll").child(body))
}

fn offers(view: &Agents, detail: &Detail) -> bool {
    let setup = detail.setup.as_ref();
    let manages = setup.is_some_and(|setup| view.me == Some(setup.manager));
    let reaches =
        setup.is_some_and(|setup| !reached_from_the_sheet(view, detail, setup).is_empty());
    manages || detail.may_start || reaches
}

/// The ways to it that stand in a row above its tabs where its day does not take the head's place.
fn reached_from_the_sheet(
    view: &Agents,
    detail: &Detail,
    setup: &AgentSetup,
) -> Vec<(&'static str, String, String)> {
    if !is_said_by_its_day(view) {
        return Vec::new();
    }
    let reach = reach(view, detail, setup.agent);
    let of = |id, way: Option<(String, String)>| way.map(|(label, link)| (id, label, link));
    let ways = [
        of("agent-sheet-open", reach.place),
        of("agent-sheet-dm", reach.dm),
    ];
    ways.into_iter().flatten().collect()
}

fn read_through(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let read = view.detail();
    let Some(detail) = read.data.ready() else {
        return div().into_any_element();
    };
    let Some(setup) = detail.setup.as_ref() else {
        return agent_gone(agent, theme, ladder).into_any_element();
    };
    let serving = serving_of(view, agent).unwrap_or_default();
    let reached = setup.configured.reached();
    let stopped = reached.and_then(|_| no_node_words(serving));
    let tab = view.usage().tab;
    div()
        .flex()
        .flex_col()
        .when(!is_said_by_its_day(view), |page| {
            page.child(head(agent, cx, theme, ladder))
                .children(reach_row(view, detail, agent, theme, ladder))
        })
        .children(setup.configured.problem(&setup.path).map(|problem| {
            notice(
                "agent-problem",
                format!("{problem} {PROBLEM_CAPTION}"),
                true,
                theme,
                ladder,
            )
        }))
        .children(stopped.map(|words| notice("agent-no-node", words, true, theme, ladder)))
        .child(crate::usage::tabs(
            view,
            detail.threads.len(),
            cx,
            theme,
            ladder,
        ))
        .child(match tab {
            Tab::Metrics => div()
                .p(space::BLOCK)
                .child(crate::usage::metrics(agent, cx, theme, ladder))
                .into_any_element(),
            Tab::Conversations => div()
                .flex()
                .flex_col()
                .children(crate::policies::conversations_row(view, ladder, theme))
                .child(sessions(cx, theme, ladder))
                .into_any_element(),
            Tab::Record => crate::ui::work::of_agent(cx, theme, ladder),
            Tab::Calls => div()
                .p(space::BLOCK)
                .child(crate::usage::calls(agent, cx, theme, ladder))
                .into_any_element(),
            Tab::Setup => {
                let called = view.called();
                setup_rows(setup, detail, called, cx, theme, ladder).into_any_element()
            }
        })
        .into_any_element()
}

fn head(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(HEAD, move |view, _, _| {
        let (read, roll) = (view.detail(), view.roll());
        let roster = roll.roster.ready();
        let card = roster.and_then(|roster| roster.card(agent));
        let detail = read.data.ready();
        let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
        match set_up {
            Some((detail, setup)) => who(view, setup, detail, card, &theme, &ladder),
            None => div().id(HEAD),
        }
    })
}

fn who(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    card: Option<&Card>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let agent = setup.agent;
    let called = view.called();
    let name = called.name(agent);
    let state = card.map_or(State::Idle, agent_state);
    let sentence = card.map(|card| design::capital(&agent_sentence(card, called, &view.waits)));
    let mut about = Vec::new();
    if let Some((_, config)) = setup.configured.config() {
        about.push(config.model.clone());
    }
    about.push(design::plural(detail.tools.len() as u64, "tool", "tools"));
    if let Some(note) = card.and_then(|card| card.note) {
        about.push(note.to_owned());
    }
    div()
        .id(HEAD)
        .flex()
        .items_center()
        .gap(space::BLOCK)
        .p(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(design::face(
            view.faces().of(agent),
            ladder.avatar_detail,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XXS)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(space::SM)
                        .child(
                            design::heading("agent-name", name.clone(), 1, theme)
                                .text_type(ladder.heading),
                        )
                        .child(state_badge("agent-state", state, theme, ladder)),
                )
                .children(sentence.map(|sentence| div().id("agent-sentence").child(sentence)))
                .child(
                    div()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(about.join(" · ")),
                ),
        )
}

fn reach_row(
    view: &Agents,
    detail: &Detail,
    agent: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let reach = reach(view, detail, agent);
    if reach.place.is_none() && reach.dm.is_none() {
        return None;
    }
    let opens = |id: &'static str, opened: Option<(String, String)>| {
        opened.map(|(label, link)| {
            design::beside(div()).flex().flex_col().child(
                design::button(id, label, ladder, theme, move |_, _, cx: &mut App| {
                    cx.host().open_link(&link)
                })
                .kind(design::Kind::Outline),
            )
        })
    };
    Some(
        design::wraps(div().flex().gap(space::SM), ladder)
            .p(space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .children(opens("agent-open", reach.place))
            .children(opens("agent-dm", reach.dm)),
    )
}

fn sessions(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(SESSIONS, move |view, _, cx| {
        let read = view.detail();
        let sessions = read.sessions(view.called());
        let rows = walked(view, sessions, cx, &theme, &ladder);
        let listed = read.data.ready().map(|detail| {
            let head = section(
                "agent-threads",
                "Conversations",
                detail.threads.len(),
                &theme,
                &ladder,
            );
            let toggle = sessions_toggle(detail, cx, &theme, &ladder);
            let toggle = div().px(space::BLOCK).py(space::SM).child(toggle);
            [head.into_any_element(), toggle.into_any_element()]
        });
        let detail = read.data.ready();
        let empty = detail.filter(|detail| detail.threads.is_empty());
        let empty = empty.map(|detail| {
            design::quiet(no_sessions(detail.closed), &theme)
                .text_type(ladder.secondary)
                .p(space::BLOCK)
        });
        let more = sessions_more(&read, cx, &theme, &ladder);
        div()
            .id(SESSIONS)
            .flex()
            .flex_col()
            .children(listed.into_iter().flatten())
            .children(rows)
            .children(empty)
            .children(more)
    })
}

fn walked(
    view: &Agents,
    sessions: Vec<Session>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<view::Div>> {
    if sessions.is_empty() {
        return None;
    }
    let presses = sessions.iter().map(|row| {
        let id = row.id;
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.enter(Screen::Thread(id), cx)
        });
        Presses::of(row.row_id()).press(open)
    });
    let presses = presses.collect();
    let list = view.walks(List::Conversations, "Conversations", presses, cx);
    let read = view.detail();
    let goes_on = read.data.ready().is_some_and(|detail| detail.more);
    let (list, made) = design::partly(list, goes_on);
    let rows = sessions.into_iter().enumerate();
    let rows: Vec<Memo> = rows
        .map(|(at, row)| session(row, at, &made, cx, theme, ladder))
        .collect();
    Some(list.flex().flex_col().children(rows))
}

fn session(
    row: Session,
    at: usize,
    made: &Rows,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder, made) = (*theme, *ladder, made.clone());
    let lit = made.is_lit(at);
    let shown = (row.clone(), made.kept(at));
    cx.memo(row.row_id(), shown, move |_, _, _| {
        let heard = row.heard();
        let row = session_row(row, &theme, &ladder);
        let row = row.when(lit, |row| row.bg(theme.surface));
        made.option(at, row, false).aria_label(heard)
    })
}

fn session_row(row: Session, theme: &Theme, ladder: &Ladder) -> Stateful<view::Div> {
    let id = row.id;
    let named = |part: &str| SharedString::from(format!("thread-{id}-{part}"));
    let room = Place::of_key(&row.place).and_then(room_of);
    let lead = match room.is_some_and(|room| !chat_contract::is_direct(&room)) {
        true => "hash",
        false => "message-square",
    };
    let title = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .min_w_0()
        .child(design::row_title(row.label.clone(), ladder, theme))
        .when(row.is_current, |title| {
            title.child(current_badge(named("current"), theme, ladder))
        })
        .when(row.is_bound, |title| {
            title.child(bound_badge(named("bound"), theme, ladder))
        })
        .children(crate::ui::failing_badge(
            named("failing"),
            row.failing.as_ref(),
            row.closed,
            theme,
            ladder,
        ));
    let model = row.model.clone().map(|model| {
        design::row_caption(model, ladder, theme)
            .id(named("model"))
            .min_w_0()
    });
    let frames = row.frames.clone();
    let (badge, words) = match row.closed {
        true => (closed_badge(named("state"), theme, ladder), frames),
        false => (
            state_badge(named("state"), row.state, theme, ladder),
            match &row.words {
                Some(words) => format!("{words} · {frames}"),
                None => frames,
            },
        ),
    };
    let words = row.topic.clone().unwrap_or(words);
    opens(
        row.row_id(),
        glyph(lead, theme, ladder),
        badged(title, Some(badge), Some(words), theme, ladder).children(model),
        Some(row.ago.clone()),
        theme,
        ladder,
    )
}

fn setup_rows(
    setup: &AgentSetup,
    detail: &Detail,
    called: Called,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let agent = setup.agent;
    let row = |part: Part, icon: &'static str, title: &'static str, caption: String| {
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.go(Screen::Part(agent, part), cx)
        });
        opening_row(
            format!("agent-part-{}", part_key(part)),
            glyph(icon, theme, ladder),
            design::row_words(design::row_title(title, ladder, theme))
                .child(design::row_caption(caption, ladder, theme)),
            None,
            theme,
            ladder,
            open,
        )
    };
    let mut model = Vec::new();
    if let Some((_, config)) = setup.configured.config() {
        model.push(config.model.clone());
        model.push(lower(thinking_words(config.thinking)));
    }
    model.push(design::plural(detail.tools.len() as u64, "tool", "tools"));
    let mut file = setup.path.clone();
    if let Some(writers) = &detail.config_writers {
        file.push_str(&format!(" · {}", may_change(writers, &setup.path, called)));
    }
    let file_row =
        runs_here(&setup.configured).then(|| row(Part::File, "file", "Configuration file", file));
    div()
        .flex()
        .flex_col()
        .child(design::section_head("agent-setup", "Setup", ladder, theme))
        .child(row(
            Part::Model,
            "settings",
            "Model, thinking, tools",
            model.join(" · "),
        ))
        .children(file_row)
        .child(row(
            Part::Prompt,
            "file-text",
            "System prompt",
            prompt_words(&setup.configured),
        ))
}

fn part_key(part: Part) -> &'static str {
    match part {
        Part::Model => "model",
        Part::File => "file",
        Part::Prompt => "prompt",
        Part::Usage => "usage",
    }
}

pub(super) fn part(
    agent: u64,
    part: Part,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(PART, move |view, _, cx| {
        part_page(view, agent, part, cx, &theme, &ladder)
    });
    page.into_any_element()
}

fn part_page(
    view: &Agents,
    agent: u64,
    part: Part,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Page {
    let title = match part {
        Part::Model => "Model, thinking, tools",
        Part::File => "Configuration file",
        Part::Prompt => "System prompt",
        Part::Usage => "Usage",
    };
    let page = super::page(PART, title, view, cx, theme, ladder).caption(view.agent_name(agent));
    let body = agent_to_come(view, cx, theme, ladder).unwrap_or_else(|| {
        let read = view.detail();
        let Some(detail) = read.data.ready() else {
            return div().into_any_element();
        };
        let Some(setup) = detail.setup.as_ref() else {
            return agent_gone(agent, theme, ladder).into_any_element();
        };
        match part {
            Part::Model => model_part(view, setup, detail, cx, theme, ladder),
            Part::File => file_part(view, setup, detail, theme, ladder),
            Part::Prompt => prompt_part(setup, theme, ladder),
            Part::Usage => crate::usage::metrics(agent, cx, theme, ladder),
        }
    });
    page.child(scroller("part-scroll").child(body))
}

fn model_part(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if view.setup_draft.agent == Some(setup.agent) {
        return editor(view, cx, theme, ladder)
            .p(space::BLOCK)
            .into_any_element();
    }
    let called = view.called();
    let name = called.name(setup.agent);
    let edit = (view.me.is_some() && setup.configured.config().is_some()).then(|| {
        let opening = Press::Open(Box::new(setup.clone()));
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.press_setup(opening.clone(), cx)
        });
        let button = design::button("setup-edit", "Edit front matter", ladder, theme, open)
            .kind(design::Kind::Outline);
        div().flex().flex_col().p(space::BLOCK).child(button)
    });
    let muted = |words: String| div().text_color(theme.muted).child(words);
    let mut facts = div().flex().flex_col().child(fact(
        "part-configured",
        "Configured",
        configured_words(&setup.configured),
        theme,
        ladder,
    ));
    if let Some((_, config)) = setup.configured.config() {
        let serving = serving_of(view, setup.agent).unwrap_or_default();
        facts = facts
            .child(fact(
                "part-model",
                "Model",
                div()
                    .child(config.model.clone())
                    .children(model_more(setup, serving).map(muted)),
                theme,
                ladder,
            ))
            .child(fact(
                "part-thinking",
                "Thinking",
                thinking_words(config.thinking),
                theme,
                ladder,
            ))
            .child(fact(
                "part-max-output",
                "Max output",
                format!("{} tokens", design::grouped(config.max_tokens.into())),
                theme,
                ladder,
            ))
            .child(fact(
                "part-server-tools",
                "Server tools",
                server_tools_words(&config.server_tools),
                theme,
                ladder,
            ))
            .child(fact(
                "part-listen",
                "Listens to",
                listen_words(&config.listen, called),
                theme,
                ladder,
            ));
    }
    if let Some(reached) = setup.configured.reached() {
        facts = facts.child(fact(
            "part-window",
            "Window",
            window_words(reached.window),
            theme,
            ladder,
        ));
    }
    if setup.configured.config().is_some() {
        facts = facts.child(fact(
            "part-compacts",
            "Compacts at",
            compacts_line(setup.configured.compact_at()),
            theme,
            ladder,
        ));
    }
    facts
        .child(fact(
            "part-tools",
            "Tools",
            tools_words(detail, &name),
            theme,
            ladder,
        ))
        .children(
            view::keyed(&detail.tools, |tool| format!("tool-{}", tool.name)).map(|(id, tool)| {
                design::row(id, ladder, theme)
                    .child(
                        design::mono(tool.name.clone())
                            .text_type(ladder.code)
                            .flex_1()
                            .min_w_0(),
                    )
                    .when(tool.writes, |row| {
                        row.child(
                            div()
                                .text_type(ladder.caption)
                                .text_color(theme.muted)
                                .child(format!("writes as {name}")),
                        )
                    })
            }),
        )
        .children(edit)
        .into_any_element()
}

fn file_part(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let link = file_link(&view.chain, &setup.path);
    let path = design::mono(setup.path.clone())
        .text_type(ladder.code)
        .whitespace_normal();
    let file = match link {
        Some(link) => {
            let row = design::row("agent-file", ladder, theme)
                .min_h(ladder.row_tall)
                .child(
                    design::row_words(div().child(path)).child(design::row_caption(
                        read_at(&setup.configured),
                        ladder,
                        theme,
                    )),
                )
                .child(design::icon("external-link", ladder.icon_row).text_color(theme.faint));
            design::pressed(row, ladder)
                .role(Role::Link)
                .focusable()
                .on_click(move |_, _, cx: &mut App| cx.host().open_link(&link))
                .into_any_element()
        }
        None => fact("agent-file", "Path", path, theme, ladder).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .child(file)
        .children(detail.config_writers.as_ref().map(|writers| {
            fact(
                "part-writers",
                "Who may change it",
                design::capital(&may_change(writers, &setup.path, view.called())),
                theme,
                ladder,
            )
        }))
        .child(fact(
            "part-answers",
            "Answers",
            answers(&detail.ownership, view.called()),
            theme,
            ladder,
        ))
        .into_any_element()
}

fn prompt_part(setup: &AgentSetup, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let shown = prompt(&setup.configured)
        .ok()
        .filter(|prompt| !prompt.is_empty())
        .map(str::to_owned);
    match shown {
        Some(prompt) => div()
            .id("agent-system")
            .p(space::BLOCK)
            .child(prompt)
            .into_any_element(),
        None => design::quiet(prompt_words(&setup.configured), theme)
            .text_type(ladder.secondary)
            .p(space::BLOCK)
            .into_any_element(),
    }
}

pub(super) fn sheet(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if view.sheet != Some(Sheet::Agent) {
        return None;
    }
    let read = view.detail();
    let detail = read.data.ready().filter(|detail| offers(view, detail))?;
    let setup = detail.setup.as_ref()?;
    let name = view.agent_name(agent);
    let manages = view.me == Some(setup.manager);
    let current = setup.current;
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let head = design::sheet_head("agent-sheet-head", theme)
        .flex_row()
        .items_center()
        .gap(space::LG)
        .child(design::face(
            view.faces().of(agent),
            ladder.avatar_sheet,
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_type(ladder.title).child(name.clone()))
                .child(
                    div()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(match manages {
                            true => "manager actions",
                            false => "conversation actions",
                        }),
                ),
        );
    let body = match view.arming {
        Some(Arm::Remove(armed)) if armed == agent => {
            removing(view, &name, agent, cx, theme, ladder).into_any_element()
        }
        Some(Arm::Rename(armed)) if armed == agent => {
            renaming(view, &name, agent, cx, theme, ladder).into_any_element()
        }
        Some(Arm::Revoke(armed)) if armed == agent => {
            revoking(view, &name, agent, cx, theme, ladder).into_any_element()
        }
        _ => {
            let edit_name = name.clone();
            let edit = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.edit(&edit_name, cx)
            });
            let renew = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.converse(harness_contract::Op::NewThread { agent }, cx)
            });
            let fork = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.converse(harness_contract::Op::ForkThread { agent }, cx)
            });
            let arm = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.arm(Arm::Remove(agent), window, cx)
            });
            let begins = detail.may_start;
            let claims = view.claims(agent, setup.manager);
            let claim = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.converse(harness_contract::Op::ClaimConversations { agent }, cx)
            });
            let acts = setup.standing != identity_contract::Standing::Revoked;
            let edits = runs_here(&setup.configured);
            let rename = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.arm(Arm::Rename(agent), window, cx)
            });
            let (slug, word, toggled) = standing_toggle(agent, setup.standing);
            let toggle =
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(toggled, cx));
            let revoke = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.arm(Arm::Revoke(agent), window, cx)
            });
            let ways = reached_from_the_sheet(view, detail, setup).into_iter();
            let ways = ways.map(|(id, label, link)| {
                let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                    view.show_sheet(None, cx);
                    cx.host().open_link(&link);
                });
                design::sheet_row(id, label, ladder, theme, open).icon("arrow-up-right")
            });
            div()
                .flex()
                .flex_col()
                .children(ways)
                .when(manages && edits, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-edit",
                            "Edit configuration",
                            ladder,
                            theme,
                            edit,
                        )
                        .icon("pencil"),
                    )
                })
                .when(manages && acts, |rows| {
                    rows.child(design::sheet_row(
                        "agent-sheet-rename",
                        "Rename",
                        ladder,
                        theme,
                        rename,
                    ))
                    .child(design::sheet_row(
                        SharedString::from(format!("agent-sheet-{slug}")),
                        word,
                        ladder,
                        theme,
                        toggle,
                    ))
                })
                .when(claims, |rows| {
                    rows.child(
                        design::sheet_row("agent-sheet-claim", CLAIM, ladder, theme, claim)
                            .icon("shield")
                            .hint(CLAIM_HINT),
                    )
                })
                .when(begins, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-new",
                            "New conversation",
                            ladder,
                            theme,
                            renew,
                        )
                        .icon("plus")
                        .hint("starts from nothing"),
                    )
                })
                .when(begins && current.is_some(), |rows| {
                    rows.child(
                        design::sheet_row("agent-sheet-fork", "Fork", ladder, theme, fork)
                            .icon("git-branch")
                            .hint("keeps the current context"),
                    )
                })
                .when(manages, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-remove",
                            "Take back from harness",
                            ladder,
                            theme,
                            arm,
                        )
                        .icon("x")
                        .hint("second press confirms")
                        .danger(),
                    )
                })
                .when(manages && acts, |rows| {
                    rows.child(
                        design::sheet_row("agent-sheet-revoke", "Revoke", ladder, theme, revoke)
                            .hint("second press confirms")
                            .danger(),
                    )
                })
                .into_any_element()
        }
    };
    Some(
        design::sheet("agent-sheet", "Agent actions", ladder, theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .pb(space::BLOCK)
                    .child(head)
                    .child(body),
            )
            .into_any_element(),
    )
}

fn removing(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let confirm = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Remove(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    confirm_card(
        "agent-removing",
        removes(name),
        design::form_verbs(
            design::button("agent-remove-cancel", "Cancel", ladder, theme, cancel)
                .kind(design::Kind::Quiet),
            design::button("agent-remove-confirm", "Take back", ladder, theme, confirm)
                .kind(design::Kind::Primary)
                .busy(view.acting.is_some()),
        ),
        theme,
        ladder,
    )
}

fn renaming(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let save = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Rename(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    div()
        .id("agent-renaming")
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .child(
            design::field(
                Input::new("agent-rename-name", &view.rename, "New name"),
                ladder,
                theme,
            )
            .label(renames(name)),
        )
        .child(design::form_verbs(
            design::button("agent-rename-cancel", "Cancel", ladder, theme, cancel)
                .kind(design::Kind::Quiet),
            design::button("agent-rename-save", "Save", ladder, theme, save)
                .kind(design::Kind::Primary)
                .busy(view.acting.is_some()),
        ))
}

fn revoking(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let confirm = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Revoke(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    confirm_card(
        "agent-revoking",
        revokes(name),
        design::form_verbs(
            design::button("agent-revoke-cancel", "Cancel", ladder, theme, cancel)
                .kind(design::Kind::Quiet),
            design::button("agent-revoke-confirm", "Revoke", ladder, theme, confirm)
                .kind(design::Kind::Primary)
                .busy(view.acting.is_some()),
        ),
        theme,
        ladder,
    )
}

pub(super) fn confirm_card(
    id: &'static str,
    words: String,
    verbs: view::Div,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .child(
            div()
                .text_type(ladder.secondary)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.danger)
                .child(words),
        )
        .child(verbs)
}
