//! One agent: who it is and what it is doing, where to talk to it, its conversations, its setup
//! folded (its front matter, read or edited in place, whom it answers, its file and who may change
//! it), its prompt folded, what its turns used. Its head, each tab and each conversation draw apart.
use harness_contract::AgentSetup;
use view::design::{Ladder, Presses, Rows, space, text};
use view::prelude::*;
use view::{FontWeight, Memo, Stateful};

use super::create::input;
use super::list::{ROW, walked_row};
use super::setup::editor;
use super::{
    agent_gone, agent_to_come, back, bound_badge, caption, closed_badge, current_badge, docked,
    fact, fold, folded_head, is_said_by_its_day, meter, no_node, opened, panel, sessions_more,
    sessions_toggle, state_badge,
};
use crate::detail::Session;
use crate::policies::{CLAIM, CLAIM_HINT};
use crate::read::{Card, Detail};
use crate::setup::Press;
use crate::usage::Tab;
use crate::walked::List;
use crate::words::{
    PROBLEM_CAPTION, about, agent_sentence, answers, compacts_words, context_short, file_link,
    full, may_change, model_more, no_sessions, prompt, prompt_words, reach, read_at, removes,
    renames, revokes, thinking_words, threshold_source, tools_words, window_words,
};
use crate::words::{configured_words, listen_words, runs_here, server_tools_words, serving_of};
use crate::{AGENT_MENU, AgentMenu, Agents, Arm, Screen, State, agent_state, standing_toggle};

pub(super) fn render(
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    page(agent, cx, theme, ladder).into_any_element()
}

const PAGE: &str = "agent-page";
const HEAD: &str = "agent-head";
const HEAD_IN_A_LINE: &str = "agent-head-in-a-line";
const SESSIONS: &str = "agent-sessions-listed";
const SETUP: &str = "agent-setup";

fn page(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(PAGE, move |view, _, cx| {
        let shown = match agent_to_come(view, cx, &theme, &ladder) {
            Some(to_come) => under_back(to_come, cx, &theme, &ladder),
            None => detail(view, agent, cx, &theme, &ladder),
        };
        div().id(PAGE).flex().flex_col().child(shown)
    })
}

/// What stands where an agent has no head, which draws its own way back.
fn under_back(
    shown: impl IntoElement,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(to_the_list(cx, theme, ladder))
        .child(shown)
        .into_any_element()
}

fn to_the_list(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> view::Div {
    let back = back("agent-back", "Agents".into(), cx, theme, ladder);
    div().flex().child(back)
}

fn detail(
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
        return under_back(agent_gone(agent, theme, ladder), cx, theme, ladder);
    };
    let name = view.agent_name(agent);
    let reached = setup.configured.reached();
    let stopped = reached.and_then(|reached| {
        let serving = serving_of(view, agent).unwrap_or_default();
        no_node("agent-no-node", reached.provider, serving, theme)
    });
    let tab = view.usage().tab;
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(head(agent, is_said_by_its_day(view), cx, theme, ladder))
        .children(removing(view, &name, agent, cx, theme, ladder))
        .children(renaming(view, &name, agent, cx, theme, ladder))
        .children(revoking(view, &name, agent, cx, theme, ladder))
        .children(problem(setup, theme))
        .children(stopped)
        .child(crate::usage::tabs(
            view,
            detail.threads.len(),
            cx,
            theme,
            ladder,
        ))
        .child(match tab {
            Tab::Metrics => crate::usage::metrics(agent, cx, theme, ladder),
            Tab::Conversations => sessions(cx, theme, ladder).into_any_element(),
            Tab::Record => {
                let pane_goes_on = docked(view, cx);
                let work = div()
                    .pl(space::SM)
                    .when(pane_goes_on, |work| work.pr(space::XL));
                let work = work.when(!pane_goes_on, |work| work.pr(space::SM));
                let of_agent = super::work::of_agent(cx, theme, ladder);
                work.child(of_agent).into_any_element()
            }
            Tab::Calls => crate::usage::calls(agent, cx, theme, ladder),
            Tab::Setup => setup_tab(cx, theme, ladder).into_any_element(),
        })
        .into_any_element()
}

/// Who it is and how it stands, or a line of its name where its day says the rest. The page reads
/// which, and each is a part of its own: neither is drawn again as what the page counts moves.
fn head(agent: u64, is_a_line: bool, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    let id = match is_a_line {
        true => HEAD_IN_A_LINE,
        false => HEAD,
    };
    cx.part(id, move |view, _, cx| {
        let (read, roll) = (view.detail(), view.roll());
        let roster = roll.roster.ready();
        let card = roster.and_then(|roster| roster.card(agent));
        let detail = read.data.ready();
        let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
        let head = div().id(HEAD).flex();
        let Some((detail, setup)) = set_up else {
            return head;
        };
        let back = to_the_list(cx, &theme, &ladder);
        let acts = actions(view, setup, detail, card, cx, &theme, &ladder);
        match is_a_line {
            true => {
                let name = design::heading("agent-name", view.agent_name(agent), 1, &theme);
                let name =
                    design::one_line(design::beside(name), &ladder).text_size(design::rem(15.));
                let line = head.items_center().gap(space::SM);
                let line = design::wraps(line, &ladder);
                line.child(back).child(name).child(acts)
            }
            false => {
                let who = who(view, setup, detail, card, &theme, &ladder).child(acts);
                head.flex_col().gap(space::BLOCK).child(back).child(who)
            }
        }
    })
}

fn setup_tab(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(SETUP, move |view, _, cx| {
        let read = view.detail();
        let detail = read.data.ready();
        let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
        let folds = set_up.map(|(detail, setup)| {
            let setup_fold = setup_fold(view, setup, detail, cx, &theme, &ladder);
            let prompt_fold = prompt_fold(view, setup, cx, &theme, &ladder);
            [
                setup_fold.into_any_element(),
                prompt_fold.into_any_element(),
            ]
        });
        div()
            .id(SETUP)
            .flex()
            .flex_col()
            .gap(space::BLOCK)
            .children(folds.into_iter().flatten())
    })
}

fn who(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    card: Option<&Card>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let agent = setup.agent;
    let called = view.called();
    let name = called.name(agent);
    let state = card.map_or(State::Idle, agent_state);
    let sentence = card.map(|card| design::capital(&agent_sentence(card, called, &view.waits)));
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(space::LG)
        .child(design::face(view.faces().of(agent), px(40.), theme))
        .child(
            div()
                .flex_1()
                .flex_basis(px(240.))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space::SM)
                        .child(design::heading("agent-name", name.clone(), 1, theme))
                        .child(state_badge("agent-state", state, theme, ladder)),
                )
                .children(sentence.map(|sentence| div().id("agent-sentence").child(sentence)))
                .child(caption(
                    format!("agent · {}", about(setup, detail, card, called)),
                    theme,
                )),
        )
}

fn actions(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    card: Option<&Card>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let agent = setup.agent;
    let manages = view.me == Some(setup.manager);
    let reach = reach(view, detail, agent);
    let edit_name = card.map_or_else(|| view.agent_name(agent), |card| card.name.clone());
    let edit =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.edit(&edit_name, cx));
    let acts = setup.standing != identity_contract::Standing::Revoked;
    let edits = runs_here(&setup.configured);
    let rename = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
        view.arm(Arm::Rename(agent), window, cx)
    });
    let opens = |id: &'static str, opened: Option<(String, String)>| {
        opened.map(|(label, link)| {
            design::button(id, label, ladder, theme, move |_, _, cx: &mut App| {
                cx.host().open_link(&link)
            })
            .kind(design::Kind::Outline)
        })
    };
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .children(opens("agent-open", reach.place))
        .children(opens("agent-dm", reach.dm))
        .when(manages, |actions| {
            actions
                .when(acts, |actions| {
                    actions.child(
                        design::button("agent-rename", "Rename…", ladder, theme, rename)
                            .kind(design::Kind::Outline),
                    )
                })
                .when(edits, |actions| {
                    actions.child(
                        design::button("agent-edit", "Edit…", ladder, theme, edit)
                            .kind(design::Kind::Outline),
                    )
                })
                .child(more(view, agent, cx, theme, ladder))
        })
}

fn problem(setup: &AgentSetup, theme: &Theme) -> Option<impl IntoElement + use<>> {
    let problem = setup.configured.problem(&setup.path)?;
    Some(
        panel("agent-problem", theme.danger_soft, theme)
            .child(div().font_weight(FontWeight::MEDIUM).child(problem))
            .child(caption(PROBLEM_CAPTION, theme)),
    )
}

fn setup_fold(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let called = view.called();
    let name = called.name(setup.agent);
    let manages = view.me == Some(setup.manager);
    let open = opened(view, "setup", manages);
    let label = div()
        .text_size(text::SECTION)
        .font_weight(FontWeight::SEMIBOLD)
        .child("Setup");
    let head = fold(
        "setup".into(),
        open,
        label,
        Some(read_at(&setup.configured)),
        cx,
        theme,
        ladder,
    );
    let head = folded_head(head, "setup");
    let theme = *theme;
    let muted = |words: String| div().text_color(theme.muted).child(words);
    let mut facts = div().flex().flex_wrap().gap_x(space::XL).gap_y(space::MD);
    if let Some((_, config)) = setup.configured.config() {
        let serving = serving_of(view, setup.agent).unwrap_or_default();
        facts = facts.child(
            fact_of(
                "Model",
                div()
                    .child(config.model.clone())
                    .children(model_more(setup, serving).map(muted)),
                &theme,
            )
            .w(px(240.)),
        );
        facts = facts.child(fact("Thinking", thinking_words(config.thinking), &theme).w(FACT));
        facts = facts
            .child(
                fact(
                    "Max output",
                    format!("{} tokens", design::grouped(config.max_tokens.into())),
                    &theme,
                )
                .w(FACT),
            )
            .child(
                fact(
                    "Server tools",
                    server_tools_words(&config.server_tools),
                    &theme,
                )
                .w(FACT),
            )
            .child(fact("Listens to", listen_words(&config.listen, called), &theme).w(px(240.)));
    }
    facts =
        facts.child(fact("Configured", configured_words(&setup.configured), &theme).w(px(300.)));
    facts = facts
        .child(fact("Tools", tools_words(detail, &name), &theme).w(FACT))
        .child(fact("Answers", answers(&detail.ownership, called), &theme).w(FACT));
    let file = match file_link(&view.chain, &setup.path) {
        Some(link) => design::link("agent-file", setup.path.clone(), link, ladder, &theme)
            .font_family(design::fonts::FAMILY_MONO)
            .into_any_element(),
        None => div().child(setup.path.clone()).into_any_element(),
    };
    let writers = detail
        .config_writers
        .as_ref()
        .map(|writers| format!(" · {}", may_change(writers, &setup.path, called)));
    let has_file = runs_here(&setup.configured);
    facts = facts.when(has_file, |facts| {
        facts.child(
            fact_of(
                "Configuration file",
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .child(file)
                    .children(writers.map(muted)),
                &theme,
            )
            .w(px(300.)),
        )
    });
    if let Some(reached) = setup.configured.reached() {
        facts = facts.child(fact("Window", window_words(reached.window), &theme).w(FACT));
    }
    if setup.configured.config().is_some() {
        let threshold = setup.configured.compact_at();
        let compacts = div()
            .child(compacts_words(threshold))
            .children(threshold_source(threshold).map(muted));
        facts = facts.child(fact_of("Compacts at", compacts, &theme).w(px(240.)));
    }
    let editing = view.setup_draft.agent == Some(setup.agent);
    let readable = setup.configured.config().is_some();
    let edit = (view.me.is_some() && readable && !editing).then(|| {
        let opening = Press::Open(Box::new(setup.clone()));
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.press_setup(opening.clone(), cx)
        });
        let button = design::button("setup-edit", "Edit front matter…", ladder, &theme, open)
            .kind(design::Kind::Outline);
        div().flex().pl(space::BLOCK).child(button)
    });
    let shown = match editing {
        true => editor(view, cx, &theme, ladder).max_w(px(560.)),
        false => facts,
    };
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(head)
        .when(open, |fold| {
            fold.child(shown.pl(space::BLOCK)).children(edit)
        })
}

const FACT: Pixels = px(180.);

fn fact_of(label: &'static str, value: impl IntoElement, theme: &Theme) -> view::Div {
    div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(caption(label, theme))
        .child(div().font_weight(FontWeight::MEDIUM).child(value))
}

fn prompt_fold(
    view: &Agents,
    setup: &AgentSetup,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let open = opened(view, "system", false);
    let shown = prompt(&setup.configured)
        .ok()
        .filter(|prompt| !prompt.is_empty())
        .map(str::to_owned);
    let head = fold(
        "system".into(),
        open,
        div().child("System prompt"),
        Some(prompt_words(&setup.configured)),
        cx,
        theme,
        ladder,
    );
    let head = folded_head(head, "system");
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(head)
        .children(shown.filter(|_| open).map(|prompt| {
            div()
                .id("agent-system")
                .p(space::LG)
                .border_1()
                .border_color(theme.border)
                .bg(theme.surface)
                .child(prompt)
        }))
}

fn removing(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    if view.arming != Some(Arm::Remove(agent)) {
        return None;
    }
    let confirm = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Remove(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    Some(
        panel("agent-removing", theme.danger_soft, theme)
            .child(removes(name))
            .child(
                div()
                    .flex()
                    .gap(space::SM)
                    .child(
                        design::button("agent-remove-cancel", "Cancel", ladder, theme, cancel)
                            .kind(design::Kind::Outline),
                    )
                    .child(
                        design::button("agent-remove-confirm", "Take back", ladder, theme, confirm)
                            .kind(design::Kind::Primary)
                            .enabled(view.acting.is_none()),
                    ),
            ),
    )
}

fn more(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let open =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.open_menu(agent, cx));
    let waits = view
        .menu
        .is_some_and(|menu| menu.agent == agent && menu.at.is_none());
    let placed = cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, window, cx| {
        view.place_menu(*bounds, window, cx)
    });
    div()
        .relative()
        .child(
            design::button("agent-more", "More…", ladder, theme, open).kind(design::Kind::Outline),
        )
        .when(waits, |more| {
            more.child(
                sensor("agent-menu-anchor", div().size_full())
                    .absolute()
                    .inset_0()
                    .on_bounds(placed),
            )
        })
}

pub(super) fn over(
    view: &Agents,
    screen: AnyElement,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let menu = view
        .menu
        .and_then(|menu| popup(view, menu, cx, theme, ladder));
    let close = cx.listener(|view: &mut Agents, _: &(), window, cx| view.close_menu(window, cx));
    modal_overlay("agent-menu-overlay", "Agent actions", screen, menu)
        .on_dismiss(close)
        .into_any_element()
}

fn popup(
    view: &Agents,
    menu: AgentMenu,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<design::Menu> {
    let at = menu.at?;
    let standing = view.detail().data.ready()?.setup.as_ref()?.standing;
    let agent = menu.agent;
    let acts = standing != identity_contract::Standing::Revoked;
    let mut items = Vec::new();
    if acts {
        let (slug, word, toggled) = standing_toggle(agent, standing);
        items.push((slug, word, toggled, false));
    }
    items.push(("remove", "Take back…", Arm::Remove(agent), true));
    if acts {
        items.push(("revoke", "Revoke…", Arm::Revoke(agent), true));
    }
    let moved = cx.processor(|view: &mut Agents, index: usize, _, cx| view.move_in_menu(index, cx));
    let popup = design::menu(AGENT_MENU, "Agent actions", at, theme)
        .active(menu.active)
        .on_move(moved);
    Some(
        items
            .into_iter()
            .fold(popup, |popup, (slug, word, arm, danger)| {
                let run = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                    view.run_menu(arm, window, cx)
                });
                let item =
                    design::menu_item(format!("{AGENT_MENU}/{slug}"), word, ladder, theme, run);
                popup.item(item.when(danger, |item| item.danger()))
            }),
    )
}

fn renaming(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    if view.arming != Some(Arm::Rename(agent)) {
        return None;
    }
    let save = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Rename(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    Some(
        panel("agent-renaming", theme.surface, theme)
            .child(renames(name))
            .child(input(
                Input::new("agent-rename-name", &view.rename, "New name"),
                theme,
            ))
            .child(
                div()
                    .flex()
                    .gap(space::SM)
                    .child(
                        design::button("agent-rename-cancel", "Cancel", ladder, theme, cancel)
                            .kind(design::Kind::Outline),
                    )
                    .child(
                        design::button("agent-rename-save", "Save", ladder, theme, save)
                            .kind(design::Kind::Primary)
                            .enabled(view.acting.is_none()),
                    ),
            ),
    )
}

fn revoking(
    view: &Agents,
    name: &str,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    if view.arming != Some(Arm::Revoke(agent)) {
        return None;
    }
    let confirm = cx
        .listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Revoke(agent), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    Some(
        panel("agent-revoking", theme.danger_soft, theme)
            .child(revokes(name))
            .child(
                div()
                    .flex()
                    .gap(space::SM)
                    .child(
                        design::button("agent-revoke-cancel", "Cancel", ladder, theme, cancel)
                            .kind(design::Kind::Outline),
                    )
                    .child(
                        design::button("agent-revoke-confirm", "Revoke", ladder, theme, confirm)
                            .kind(design::Kind::Primary)
                            .enabled(view.acting.is_none()),
                    ),
            ),
    )
}

fn claim(
    view: &Agents,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let setup = detail.setup.as_ref()?;
    let agent = setup.agent;
    if !view.claims(agent, setup.manager) {
        return None;
    }
    let press = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.converse(harness_contract::Op::ClaimConversations { agent }, cx)
    });
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .py(space::SM)
            .child(
                design::button("agent-claim", CLAIM, ladder, theme, press)
                    .kind(design::Kind::Outline)
                    .enabled(view.acting.is_none()),
            )
            .child(caption(CLAIM_HINT, theme)),
    )
}

fn sessions(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(SESSIONS, move |view, _, cx| {
        let read = view.detail();
        let sessions = read.sessions(view.called());
        let listed = read
            .data
            .ready()
            .map(|detail| listed(view, detail, sessions, cx, &theme, &ladder));
        div().id(SESSIONS).flex().flex_col().children(listed)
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
    let fits = super::side_fits(view, px(SESSION_ROW), cx);
    let rows = sessions.into_iter().enumerate();
    let rows: Vec<Memo> = rows
        .map(|(at, row)| session(row, fits, at, &made, cx, theme, ladder))
        .collect();
    Some(list.flex().flex_col().children(rows))
}

const LABELLED: f32 = 220.;
const LABELLED_LEAST: f32 = 140.;
const STANDING: f32 = 260.;
const STANDING_LEAST: f32 = 160.;
const FRAMES: f32 = 90.;
const FILL: f32 = 140.;
const AGO: f32 = 64.;
const SESSION_ROW: f32 = LABELLED_LEAST + STANDING_LEAST + FRAMES + FILL + AGO + 112.;

fn session(
    row: Session,
    fits: bool,
    at: usize,
    made: &Rows,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder, made) = (*theme, *ladder, made.clone());
    let lit = made.is_lit(at);
    let shown = (row.clone(), fits, made.kept(at));
    cx.memo(row.row_id(), shown, move |_, _, _| {
        let heard = row.heard();
        let drawn = session_row(row, fits, lit, &theme, &ladder);
        made.option(at, drawn, false).aria_label(heard)
    })
}

fn session_row(
    row: Session,
    fits: bool,
    lit: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let id = row.id;
    let column = |wide: f32, least: f32| match fits {
        true => div().w(px(wide)).min_w(px(least)),
        false => div().flex_1().flex_basis(px(least)).min_w_0(),
    };
    let named = |part: &str| SharedString::from(format!("thread-{id}-{part}"));
    let state = match row.closed {
        true => closed_badge(named("state"), theme, ladder),
        false => state_badge(named("state"), row.state, theme, ladder),
    };
    let fill = match (
        meter(row.context, row.window, row.threshold, 96., theme),
        full(row.context, row.window),
    ) {
        (Some(bar), Some(pct)) => div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(bar)
            .child(caption(format!("{pct}%"), theme))
            .into_any_element(),
        _ => caption(context_short(row.context, row.window), theme).into_any_element(),
    };
    let failing = super::failing_badge(
        named("failing"),
        row.failing.as_ref(),
        row.closed,
        theme,
        ladder,
    );
    let model = row.model.clone();
    let model = model.map(|model| caption(model, theme).id(named("model")).truncate());
    let topic = row.topic.clone();
    let topic = topic.map(|topic| caption(topic, theme).id(named("topic")).truncate());
    let label = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            div()
                .min_w_0()
                .truncate()
                .when(!row.closed, |label| label.font_weight(FontWeight::MEDIUM))
                .child(row.label.clone()),
        )
        .when(row.is_current, |label| {
            label.child(current_badge(named("current"), theme, ladder))
        })
        .when(row.is_bound, |label| {
            label.child(bound_badge(named("bound"), theme, ladder))
        })
        .children(failing);
    let words = row.words.clone();
    walked_row(row.row_id(), lit, theme)
        .when(!fits, |row| row.flex_wrap())
        .when(row.closed, |row| row.text_color(theme.muted))
        .child(
            column(LABELLED, LABELLED_LEAST)
                .flex()
                .flex_col()
                .child(label)
                .children(model)
                .children(topic),
        )
        .child(
            column(STANDING, STANDING_LEAST)
                .flex()
                .items_center()
                .gap(space::SM)
                .child(state)
                .children(words.map(|words| caption(words, theme).truncate())),
        )
        .child(caption(row.frames.clone(), theme).flex_none().w(px(FRAMES)))
        .child(div().flex_none().w(px(FILL)).child(fill))
        .child(
            caption(format!("{} ago", row.ago), theme)
                .flex_1()
                .min_w(px(AGO))
                .text_right(),
        )
        .child(design::chevron(ladder, theme))
}

fn listed(
    view: &Agents,
    detail: &Detail,
    sessions: Vec<Session>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let policy = crate::policies::conversations_row(view, ladder, theme);
    let claim = claim(view, detail, cx, theme, ladder);
    let toggle = sessions_toggle(detail, cx, theme, ladder);
    let more = sessions_more(&view.detail(), cx, theme, ladder);
    let current = detail.setup.as_ref().and_then(|setup| setup.current);
    let rows = walked(view, sessions, cx, theme, ladder);
    let agent = detail.setup.as_ref().map(|setup| setup.agent);
    let actions = agent.filter(|_| detail.may_start).map(|agent| {
        let renew = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.converse(harness_contract::Op::NewThread { agent }, cx)
        });
        let fork = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.converse(harness_contract::Op::ForkThread { agent }, cx)
        });
        let idle = view.acting.is_none();
        div()
            .flex()
            .gap(space::SM)
            .child(
                design::button("agent-new-thread", "New conversation", ladder, theme, renew)
                    .kind(design::Kind::Outline)
                    .enabled(idle),
            )
            .child(
                design::button("agent-fork-thread", "Fork", ladder, theme, fork)
                    .kind(design::Kind::Outline)
                    .enabled(idle && current.is_some()),
            )
    });
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(space::SM)
                .min_h(ROW)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(space::SM)
                        .child(design::heading("agent-threads", "Conversations", 2, theme))
                        .child(caption(detail.threads.len().to_string(), theme))
                        .child(toggle),
                )
                .children(actions),
        )
        .children(policy)
        .children(claim)
        .children(rows)
        .when(detail.threads.is_empty(), |list| {
            list.child(
                div()
                    .py(space::SM)
                    .child(design::quiet(no_sessions(detail.closed), theme)),
            )
        })
        .children(more)
}
