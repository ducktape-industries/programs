//! One agent: who it is and what it is doing, where to talk to it, its conversations, and its
//! setup as rows that each open a page of it (the model's edits the front matter); the writes on
//! it open as a sheet from the title row.
use harness_contract::AgentSetup;
use identity_role::Standing;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Memo, Stateful, UntilRead};

use super::parts::{actions, fact, glyph, notice, opening_row, scroller, section};
use crate::read::{Card, Detail};
use crate::setup::Press;
use crate::ui::list::name_key;
use crate::ui::setup::editor;
use crate::ui::ways::{self, Way};
use crate::ui::{
    agent_gone, agent_to_come, face_by_now, hiding, is_said_by_its_day, mends, opens_the_file,
    plans, sessions_more, sessions_toggle, state_badge, takes_an_act, unnamed,
};
use crate::usage::Tab;
use crate::walked::List;
use crate::words::{
    Called, agent_sentence, answers, compacts_line, file_link, may_change, model_served,
    no_sessions, problem_of, prompt, prompt_words, reach, read_at, renames, thinking_words,
    tool_does, tools_words, window_words,
};
use crate::words::{
    configured_words, listen_words, runs_here, server_tools_words, serving_of, unserved,
    unserved_words,
};
use crate::{Agents, Arm, Part, Screen, Sheet, State, agent_state, standing_toggle};

const PAGE: &str = "agent-page";
const PART: &str = "part-page";
const PROFILE: &str = "agent-profile";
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
    let mut page = super::page(PAGE, name, view, cx, theme, ladder).goes_on(name_key(agent));
    if let Some(setup) = detail.and_then(|detail| detail.setup.as_ref()) {
        page = page.caption(whose(setup, view.called()));
    }
    if detail.is_some_and(|detail| offers(view, detail)) {
        page = page.trailing(actions("agent-actions", Sheet::Agent, cx, theme, ladder));
    }
    let body = agent_to_come(view, cx, theme, ladder)
        .unwrap_or_else(|| read_through(view, agent, cx, theme, ladder));
    page.child(scroller("agent-scroll").child(body))
}

/// The line under its name, whose end is what a narrow title row cuts, so a standing leads it.
fn whose(setup: &AgentSetup, called: Called) -> String {
    let account = say!(account_agent, agent = setup.agent);
    let manager = say!(managed_by_manager, manager = called.name(setup.manager));
    let whose = [account, manager].join(" · ");
    match setup.standing {
        Standing::Active => whose,
        Standing::Suspended => say!(suspended_whose, whose),
        Standing::Revoked => say!(revoked_whose, whose),
    }
}

fn offers(view: &Agents, detail: &Detail) -> bool {
    let setup = detail.setup.as_ref();
    let manages = setup.is_some_and(|setup| view.me == Some(setup.manager) && takes_an_act(setup));
    let reaches =
        setup.is_some_and(|setup| !reached_from_the_sheet(view, detail, setup).is_empty());
    manages || detail.may_start || reaches
}

/// The ways to it, which stand in a row under its tabs on every page but its Work.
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
    let account = crate::ui::external::controls(view, detail, cx, theme, ladder);
    let Some(setup) = detail.setup.as_ref() else {
        return match account {
            Some(page) => page.p(space::BLOCK).into_any_element(),
            None => agent_gone(agent, theme, ladder).into_any_element(),
        };
    };
    div()
        .children(account.map(|page| page.p(space::BLOCK)))
        .flex()
        .flex_col()
        .children(problem_of(setup).map(|problem| {
            notice(
                "agent-problem",
                format!("{problem}\n{}", say!(until_file_is_fixed_no)),
                opens_the_file(view, setup, theme, ladder),
                true,
                theme,
                ladder,
            )
        }))
        .children(unserved(view, agent).map(|why| {
            let words = unserved_words(&why);
            let id = "agent-unserved-models".to_owned();
            let models = mends(&why, id, view, theme, ladder);
            notice("agent-unserved", words, models, true, theme, ladder)
        }))
        .children(plans::of_agent(view, agent, cx, theme, ladder))
        .child(crate::usage::tabs(
            view,
            detail.threads.len(),
            cx,
            theme,
            ladder,
        ))
        .child(tab_that_stands(view, agent, cx, theme, ladder))
        .into_any_element()
}

fn tab_that_stands(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> UntilRead {
    let (theme, ladder) = (*theme, *ladder);
    let (tab, is_read) = (view.usage().tab, view.is_agents_tab_read(agent));
    let which = view.agents_tab_that_stands();
    let room = div().id("agent-tab");
    cx.until_read(room, which, is_read, move |view, _, cx| {
        let (theme, ladder) = (&theme, &ladder);
        let page = div().flex().flex_col();
        let read = view.detail();
        let detail = read.data.ready().filter(|_| !is_said_by_its_day(view));
        let above = div()
            .flex()
            .flex_col()
            .children(detail.map(|_| profile(agent, cx, theme, ladder)))
            .children(detail.and_then(|detail| reach_row(view, detail, agent, theme, ladder)));
        above.child(match tab {
            Tab::Metrics => page
                .p(space::BLOCK)
                .child(crate::usage::metrics(agent, cx, theme, ladder)),
            Tab::Conversations => page
                .children(crate::policies::conversations_row(view, ladder, theme))
                .child(sessions(cx, theme, ladder)),
            Tab::Record => page.child(crate::ui::work::of_agent(cx, theme, ladder)),
            Tab::Calls => page
                .p(space::BLOCK)
                .child(crate::usage::calls(agent, cx, theme, ladder)),
            Tab::Setup => {
                let (read, called) = (view.detail(), view.called());
                let detail = read.data.ready();
                let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
                let rows = set_up
                    .map(|(detail, setup)| setup_rows(setup, detail, called, cx, theme, ladder));
                let hides = set_up.and_then(|(detail, setup)| {
                    hiding::setting(view, setup, detail, cx, theme, ladder)
                });
                page.children(rows).children(hides)
            }
        })
    })
}

/// Who it is and how it stands, under the tabs of every page but its Work, whose day says it.
fn profile(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(PROFILE, move |view, _, cx| {
        let (read, roll) = (view.detail(), view.roll());
        let roster = roll.roster.ready();
        let card = roster.and_then(|roster| roster.card(agent));
        let detail = read.data.ready();
        let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
        match set_up {
            Some((detail, setup)) => who(view, setup, detail, card, cx, &theme, &ladder),
            None => div().id(PROFILE),
        }
    })
}

fn who(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    card: Option<&Card>,
    cx: &App,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let agent = setup.agent;
    let called = view.called();
    let state = card.map_or(State::Idle, agent_state);
    let sentence = card.map(|card| design::capital(&agent_sentence(card, called, &view.waits())));
    let mut about = Vec::new();
    if let Some((_, config)) = setup.configured.config() {
        about.push(config.model.clone());
    }
    about.push(say!(count_of_tools, tools = detail.tools.len()));
    div()
        .id(PROFILE)
        .flex()
        .items_center()
        .gap(space::BLOCK)
        .p(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(face_by_now(
            "agent-face",
            view,
            agent,
            card,
            ladder.avatar_detail,
            theme,
            cx,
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
                        .child(state_badge("agent-state", state, theme, ladder)),
                )
                .children(sentence.map(|sentence| div().id("agent-sentence").child(sentence)))
                .child(
                    div()
                        .text_type(ladder.secondary)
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
        let ways: Vec<Way> = {
            let record = view.record();
            let sessions = read.sessions(view.called()).into_iter();
            let ways = sessions.map(|row| Way::of_session(view, &record, &row));
            ways.collect()
        };
        const LABEL: Words = crate::sentences::conversations;
        let goes_on = read.data.ready().is_some_and(|detail| detail.more);
        let list = (List::Conversations, goes_on);
        let rows = ways::listed(view, list, LABEL.said(), ways, cx, &theme, &ladder);
        let listed = read.data.ready().map(|detail| {
            let head = section(
                "agent-threads",
                say!(conversations),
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
            format!("agent-part-{}", part.word()),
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
        let thinking = thinking_words(config.thinking);
        model.push(say!(model_and_thinking, model = config.model, thinking));
    }
    model.push(say!(count_of_tools, tools = detail.tools.len()));
    let mut file = setup.path.clone();
    if let Some(writers) = &detail.config_writers {
        file.push_str(&format!(" · {}", may_change(writers, &setup.path, called)));
    }
    let file_row = runs_here(&setup.configured)
        .then(|| row(Part::File, "file", say!(configuration_file), file));
    const PROMPT: (&str, Words) = ("file-text", crate::sentences::system_prompt);
    let said = prompt_words(&setup.configured);
    let prompt_row = match prompt(&setup.configured) {
        Ok(prompt) if !prompt.is_empty() => row(Part::Prompt, PROMPT.0, PROMPT.1.said(), said),
        _ => design::row("agent-prompt-none", ladder, theme)
            .min_h(ladder.row_tall)
            .child(glyph(PROMPT.0, theme, ladder))
            .child(
                design::row_words(design::row_title(PROMPT.1, ladder, theme))
                    .child(design::row_caption(said, ladder, theme)),
            ),
    };
    div()
        .flex()
        .flex_col()
        .child(design::section_head(
            "agent-setup",
            say!(setup),
            ladder,
            theme,
        ))
        .child(row(
            Part::Model,
            "settings",
            say!(model_thinking_tools),
            model.join(" · "),
        ))
        .children(file_row)
        .child(prompt_row)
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
        Part::Model => say!(model_thinking_tools),
        Part::File => say!(configuration_file),
        Part::Prompt => say!(system_prompt),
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
    let edit = view.offers_its_front_matter(setup).then(|| {
        let opening = Press::Open(Box::new(setup.clone()));
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.press_setup(opening.clone(), cx)
        });
        let button = design::button("setup-edit", say!(edit_front_matter), ladder, theme, open)
            .kind(design::Kind::Outline);
        div().flex().flex_col().p(space::BLOCK).child(button)
    });
    let muted = |words: String| div().text_color(theme.muted).child(words);
    let mut facts = div().flex().flex_col().child(fact(
        "part-configured",
        say!(configured),
        configured_words(setup),
        theme,
        ladder,
    ));
    if let Some((_, config)) = setup.configured.config() {
        let serving = serving_of(view, setup.agent);
        facts = facts
            .child(fact(
                "part-model",
                say!(model),
                div()
                    .child(config.model.clone())
                    .children(model_served(setup, serving).map(muted)),
                theme,
                ladder,
            ))
            .child(fact(
                "part-thinking",
                say!(thinking),
                thinking_words(config.thinking),
                theme,
                ladder,
            ))
            .child(fact(
                "part-max-output",
                say!(max_output),
                say!(max_tokens_tokens, max_tokens = u64::from(config.max_tokens)),
                theme,
                ladder,
            ))
            .child(fact(
                "part-server-tools",
                say!(server_tools),
                server_tools_words(&config.server_tools),
                theme,
                ladder,
            ))
            .child(fact(
                "part-listen",
                say!(listens_to),
                listen_words(&config.listen, called),
                theme,
                ladder,
            ));
    }
    if let Some(reached) = setup.configured.reached() {
        facts = facts.child(fact(
            "part-window",
            say!(window),
            window_words(reached.window),
            theme,
            ladder,
        ));
    }
    if setup.configured.config().is_some() {
        facts = facts.child(fact(
            "part-compacts",
            say!(compacts_at),
            compacts_line(setup.configured.compact_at()),
            theme,
            ladder,
        ));
    }
    facts
        .child(fact(
            "part-tools",
            say!(tools),
            tools_words(detail, &name),
            theme,
            ladder,
        ))
        .children(
            view::keyed(&detail.tools, |tool| format!("tool-{}", tool.name)).map(|(id, tool)| {
                design::row(id, ladder, theme)
                    .child(
                        design::mono(tool.name.clone())
                            .text_type(ladder.secondary)
                            .flex_1()
                            .min_w_0(),
                    )
                    .children(tool_does(tool, &name).map(|does| {
                        div()
                            .text_type(ladder.secondary)
                            .text_color(theme.muted)
                            .child(does)
                    }))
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
    let link = file_link(&view.chain, view.files.program(), &setup.path);
    let path = design::mono(setup.path.clone())
        .text_type(ladder.secondary)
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
        None => fact("agent-file", say!(path), path, theme, ladder).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .child(file)
        .children(detail.config_writers.as_ref().map(|writers| {
            fact(
                "part-writers",
                say!(who_may_change_it),
                design::capital(&may_change(writers, &setup.path, view.called())),
                theme,
                ladder,
            )
        }))
        .child(fact(
            "part-answers",
            say!(answers),
            answers(detail.ownership(), view.called()),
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
    let roll = view.roll();
    let roster = roll.roster.ready();
    let card = roster.and_then(|roster| roster.card(agent));
    let manages = view.me == Some(setup.manager);
    let current = setup.current;
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let head = design::sheet_head("agent-sheet-head", theme)
        .flex_row()
        .items_center()
        .gap(space::LG)
        .child(face_by_now(
            "agent-sheet-face",
            view,
            agent,
            card,
            ladder.avatar_sheet,
            theme,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_type(ladder.title).child(name.clone()))
                .child(
                    div()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .child(match manages {
                            true => say!(manager_actions),
                            false => say!(conversation_actions_in_text),
                        }),
                ),
        );
    let body = match view.arming {
        Some(Arm::Rename(armed)) if armed == agent => {
            renaming(view, &name, agent, cx, theme, ladder).into_any_element()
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
            let takes_back = manages && runs_here(&setup.configured);
            let take_back = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.act(Arm::Remove(agent), cx)
            });
            let begins = detail.may_start;
            let claims = view.claims(setup);
            let claim = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.converse(harness_contract::Op::ClaimConversations { agent }, cx)
            });
            let acts = setup.standing != Standing::Revoked;
            let edits = view.offers_an_edit(setup);
            let rename = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.arm(Arm::Rename(agent), window, cx)
            });
            let (slug, word, toggled) = standing_toggle(agent, setup.standing);
            let toggle =
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(toggled, cx));
            let toggle_icon = match toggled {
                Arm::Resume(_) => "play",
                _ => "circle-pause",
            };
            let revoke = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.act(Arm::Revoke(agent), cx)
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
                .when(edits, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-edit",
                            say!(edit_configuration),
                            ladder,
                            theme,
                            edit,
                        )
                        .icon("pencil"),
                    )
                })
                .when(manages && acts, |rows| {
                    let toggles = SharedString::from(format!("agent-sheet-{slug}"));
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-rename",
                            say!(rename),
                            ladder,
                            theme,
                            rename,
                        )
                        .icon("text-cursor-input"),
                    )
                    .children(view.photo_editor(agent).map(|visit| {
                        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                            view.show_sheet(None, cx);
                            cx.host().visit(visit.clone());
                        });
                        design::sheet_row(
                            "agent-sheet-photo",
                            say!(change_photo),
                            ladder,
                            theme,
                            open,
                        )
                        .icon("image")
                    }))
                    .child(
                        design::sheet_row(toggles, word, ladder, theme, toggle).icon(toggle_icon),
                    )
                })
                .when(claims, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-claim",
                            say!(claim_who_starts_them),
                            ladder,
                            theme,
                            claim,
                        )
                        .icon("shield")
                        .about(say!(your_policies_decide_it_from)),
                    )
                })
                .when(begins, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-new",
                            say!(new_conversation),
                            ladder,
                            theme,
                            renew,
                        )
                        .icon("plus")
                        .hint(say!(starts_from_nothing)),
                    )
                })
                .when(begins && current.is_some(), |rows| {
                    rows.child(
                        design::sheet_row("agent-sheet-fork", say!(fork), ladder, theme, fork)
                            .icon("git-branch")
                            .hint(say!(keeps_current_context)),
                    )
                })
                .when(takes_back, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-remove",
                            say!(stop_running_it_here),
                            ladder,
                            theme,
                            take_back,
                        )
                        .icon("x")
                        .about(say!(it_stops_answering_its_conversations))
                        .danger(),
                    )
                })
                .when(manages && acts, |rows| {
                    rows.child(
                        design::sheet_row(
                            "agent-sheet-revoke",
                            say!(revoke),
                            ladder,
                            theme,
                            revoke,
                        )
                        .icon("ban")
                        .about(say!(it_stops_for_good_and))
                        .danger(),
                    )
                })
                .into_any_element()
        }
    };
    Some(
        design::sheet("agent-sheet", say!(agent_actions), ladder, theme)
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

pub(in crate::ui) fn renaming(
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
                Input::new("agent-rename-name", &view.rename, say!(new_name)),
                ladder,
                theme,
            )
            .label(renames(name)),
        )
        .children(unnamed(view, theme))
        .child(design::form_verbs(
            design::button("agent-rename-cancel", say!(cancel), ladder, theme, cancel)
                .kind(design::Kind::Quiet),
            design::button("agent-rename-save", say!(save), ladder, theme, save)
                .kind(design::Kind::Primary)
                .busy(view.acting.is_some()),
        ))
}
