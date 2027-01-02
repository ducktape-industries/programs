//! One agent: who it is and what it is doing, where to talk to it, its conversations, its setup
//! folded (its front matter, read or edited in place, whom it answers, its file and who may change
//! it), its prompt and its tools folded, what its turns used. Its head, each tab and each
//! conversation draw apart.
use harness_contract::{AgentSetup, Op};
use view::design::{Ladder, space, text};
use view::prelude::*;
use view::{FontWeight, Memo, UntilRead};

use super::create::input;
use super::list::ROW;
use super::setup::editor;
use super::ways::{self, Way};
use super::{
    agent_gone, agent_to_come, asks, back, caption, docked, face_by_now, fact, fold, folded_head,
    hiding, holds_nothing, is_said_by_its_day, nobody_answers, opened, opens_the_file, panel,
    plans, sessions_more, sessions_toggle, state_badge, takes_an_act, unnamed,
};
use crate::detail::Session;
use crate::read::{Card, Detail};
use crate::setup::Press;
use crate::usage::Tab;
use crate::walked::List;
use crate::words::{
    about, agent_sentence, answers, compacts_words, file_link, may_change, model_served,
    no_sessions, prompt, prompt_words, reach, read_at, renames, thinking_words, threshold_source,
    tool_does, tools_words, window_words,
};
use crate::words::{
    configured_words, listen_words, problem_of, runs_here, server_tools_words, serving_of, unserved,
};
use crate::{AGENT_MENU, AgentMenu, Agents, Arm, State, agent_state, standing_toggle};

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
const PROFILE: &str = "agent-profile";
const SESSIONS: &str = "agent-sessions-listed";
const SETUP: &str = "agent-setup";

fn page(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(PAGE, move |view, _, cx| {
        let shown = match agent_to_come(view, cx, &theme, &ladder) {
            Some(to_come) => under_back(view, to_come, cx, &theme, &ladder),
            None => detail(view, agent, cx, &theme, &ladder),
        };
        div().id(PAGE).flex().flex_col().child(shown)
    })
}

fn under_back(
    view: &Agents,
    shown: impl IntoElement,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(div().id(HEAD).child(to_its_tab(view, cx, theme, ladder)))
        .child(shown)
        .into_any_element()
}

fn to_its_tab(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let back = back("agent-back", view.parent_name(), cx, theme, ladder);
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
    let account = super::external::controls(view, detail, cx, theme, ladder);
    let Some(setup) = detail.setup.as_ref() else {
        return match account {
            Some(page) => under_back(view, page, cx, theme, ladder),
            None => under_back(view, agent_gone(agent, theme, ladder), cx, theme, ladder),
        };
    };
    let name = view.agent_name(agent);
    let stopped = unserved(view, agent);
    let stopped = stopped.map(|why| nobody_answers("agent-unserved", view, &why, theme, ladder));
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(head(agent, cx, theme, ladder))
        .children(renaming(view, &name, agent, cx, theme, ladder))
        .children(account)
        .children(problem(view, setup, theme, ladder))
        .children(stopped)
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
        let profile = (!is_said_by_its_day(view)).then(|| profile(agent, cx, theme, ladder));
        let page = div().flex().flex_col().gap(space::BLOCK).children(profile);
        page.child(match tab {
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
    })
}

/// The line above the tabs, the same over each of them, so a press on one moves none.
fn head(agent: u64, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(HEAD, move |view, _, cx| {
        let read = view.detail();
        let detail = read.data.ready();
        let set_up = detail.and_then(|detail| Some((detail, detail.setup.as_ref()?)));
        let head = div().id(HEAD).flex();
        let Some((detail, setup)) = set_up else {
            return head;
        };
        let back = to_its_tab(view, cx, &theme, &ladder);
        let acts = actions(view, setup, detail, cx, &theme, &ladder);
        let name = design::heading("agent-name", view.called().name(agent), 1, &theme);
        let name = design::one_line(design::beside(name), &ladder);
        let line = design::wraps(head.items_center().gap(space::SM), &ladder);
        line.child(back).child(name).child(acts)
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
        let who = set_up.map(|(detail, setup)| who(view, setup, detail, card, cx, &theme, &ladder));
        div().id(PROFILE).children(who)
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
            let tools_fold = tools_fold(view, setup, detail, cx, &theme, &ladder);
            let hides = hiding::setting(view, setup, detail, cx, &theme, &ladder);
            let folds = [
                setup_fold.into_any_element(),
                prompt_fold.into_any_element(),
                tools_fold.into_any_element(),
            ];
            folds
                .into_iter()
                .chain(hides.map(IntoElement::into_any_element))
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
    cx: &App,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let called = view.called();
    let state = card.map_or(State::Idle, agent_state);
    let sentence = card.map(|card| design::capital(&agent_sentence(card, called, &view.waits())));
    let sentence =
        sentence.map(|sentence| design::beside(div()).id("agent-sentence").child(sentence));
    let stands = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(state_badge("agent-state", state, theme, ladder))
        .children(sentence);
    let about = say!(agent_called, called = about(setup, detail, called));
    div()
        .flex()
        .items_center()
        .gap(space::LG)
        .child(face_by_now(
            "agent-face",
            view,
            setup.agent,
            card,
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
                .gap(space::HAIR)
                .child(stands)
                .child(caption(about, theme)),
        )
}

fn actions(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let agent = setup.agent;
    let manages = view.me == Some(setup.manager);
    let reach = reach(view, detail, agent);
    let edit_name = view.agent_name(agent);
    let edit =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.edit(&edit_name, cx));
    let acts = setup.standing != identity_role::Standing::Revoked;
    let edits = view.offers_an_edit(setup);
    let rename = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
        view.arm(Arm::Rename(agent), window, cx)
    });
    let opens = |id: &'static str, glyph, opened: Option<(String, String)>| {
        opened
            .map(|(label, link)| design::open_header_action(id, glyph, label, link, ladder, theme))
    };
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .children(opens("agent-open", "arrow-up-right", reach.place))
        .children(opens("agent-dm", "message-circle", reach.dm))
        .when(manages, |actions| {
            actions
                .when(acts, |actions| {
                    actions.child(design::header_action(
                        "agent-rename",
                        "pencil",
                        say!(rename_ellipsis),
                        ladder,
                        theme,
                        rename,
                    ))
                })
                .when(edits, |actions| {
                    actions.child(design::header_action(
                        "agent-edit",
                        "file-pen",
                        say!(edit),
                        ladder,
                        theme,
                        edit,
                    ))
                })
                .when(takes_an_act(setup), |actions| {
                    actions.child(more(view, agent, cx, theme, ladder))
                })
        })
}

fn problem(
    view: &Agents,
    setup: &AgentSetup,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let problem = problem_of(setup)?;
    let file = opens_the_file(view, setup, theme, ladder);
    Some(
        panel("agent-problem", theme.danger_soft, theme)
            .child(div().font_weight(FontWeight::MEDIUM).child(problem))
            .child(caption(say!(until_file_is_fixed_no), theme))
            .children(file.map(|file| div().flex().pt(space::XS).child(file))),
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
    let manages = view.me == Some(setup.manager);
    let open = opened(view, "setup", manages);
    let label = div()
        .text_type(text::BODY)
        .font_weight(FontWeight::SEMIBOLD)
        .child(say!(setup));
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
        let serving = serving_of(view, setup.agent);
        facts = facts.child(
            fact_of(
                say!(model),
                div()
                    .child(config.model.clone())
                    .children(model_served(setup, serving).map(muted)),
                &theme,
            )
            .w(px(240.)),
        );
        facts = facts.child(fact(say!(thinking), thinking_words(config.thinking), &theme).w(FACT));
        facts = facts
            .child(
                fact(
                    say!(max_output),
                    say!(max_tokens_tokens, max_tokens = u64::from(config.max_tokens)),
                    &theme,
                )
                .w(FACT),
            )
            .child(
                fact(
                    say!(server_tools),
                    server_tools_words(&config.server_tools),
                    &theme,
                )
                .w(FACT),
            )
            .child(
                fact(
                    say!(listens_to),
                    listen_words(&config.listen, called),
                    &theme,
                )
                .w(px(240.)),
            );
    }
    facts = facts.child(fact(say!(configured), configured_words(setup), &theme).w(px(300.)));
    facts = facts.child(fact(say!(answers), answers(detail.ownership(), called), &theme).w(FACT));
    let file = match file_link(&view.chain, view.files.program(), &setup.path) {
        Some(link) => design::link("agent-file", setup.path.clone(), link, ladder, &theme)
            .font_family(design::fonts::FAMILY_MONO)
            .into_any_element(),
        None => div().child(setup.path.clone()).into_any_element(),
    };
    let writers = detail
        .config_writers
        .as_ref()
        .map(|writers| design::capital(&may_change(writers, &setup.path, called)));
    let has_file = runs_here(&setup.configured);
    facts = facts.when(has_file, |facts| {
        facts.child(
            fact_of(
                say!(configuration_file),
                div().child(file).children(writers.map(muted)),
                &theme,
            )
            .w(px(300.)),
        )
    });
    if let Some(reached) = setup.configured.reached() {
        facts = facts.child(fact(say!(window), window_words(reached.window), &theme).w(FACT));
    }
    if setup.configured.config().is_some() {
        let threshold = setup.configured.compact_at();
        let compacts = div()
            .child(compacts_words(threshold))
            .children(threshold_source(threshold).map(muted));
        facts = facts.child(fact_of(say!(compacts_at), compacts, &theme).w(px(240.)));
    }
    let editing = view.setup_draft.agent == Some(setup.agent);
    let edit = (view.offers_its_front_matter(setup) && !editing).then(|| {
        let opening = Press::Open(Box::new(setup.clone()));
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.press_setup(opening.clone(), cx)
        });
        let button = design::button(
            "setup-edit",
            say!(edit_front_matter_ellipsis),
            ladder,
            &theme,
            open,
        )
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
    let shown = prompt(&setup.configured)
        .ok()
        .filter(|prompt| !prompt.is_empty())
        .map(str::to_owned);
    let (open, said) = (
        opened(view, "system", false),
        prompt_words(&setup.configured),
    );
    const LABEL: Words = crate::sentences::system_prompt;
    let head = match shown {
        Some(_) => {
            let label = div().child(LABEL);
            fold("system".into(), open, label, Some(said), cx, theme, ladder).into_any_element()
        }
        None => holds_nothing(LABEL.said(), said, theme, ladder).into_any_element(),
    };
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

fn tools_fold(
    view: &Agents,
    setup: &AgentSetup,
    detail: &Detail,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    const LABEL: Words = crate::sentences::tools;
    let holds_some = !detail.tools.is_empty();
    let open = holds_some && opened(view, "tools", false);
    let name = view.called().name(setup.agent);
    let said = tools_words(detail, &name);
    let head = match holds_some {
        true => {
            let label = div().child(LABEL);
            fold("tools".into(), open, label, Some(said), cx, theme, ladder).into_any_element()
        }
        false => holds_nothing(LABEL.said(), said, theme, ladder).into_any_element(),
    };
    let head = folded_head(head, "tools");
    let listed = open.then(|| {
        let tools = detail.tools.iter().map(|tool| {
            let does = tool_does(tool, &name).map(|does| caption(does, theme));
            div()
                .w(px(240.))
                .child(design::mono(tool.name.clone()))
                .children(does)
        });
        let listed = div().id("agent-tools").flex().flex_wrap();
        listed
            .gap_x(space::XL)
            .gap_y(space::SM)
            .pl(space::BLOCK)
            .children(tools)
    });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(head)
        .children(listed)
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
    let menu = view.menu.filter(|menu| menu.agent == agent);
    let waits = menu.is_some_and(|menu| menu.at.is_none());
    let placed = cx.listener(|view: &mut Agents, bounds: &Bounds<Pixels>, window, cx| {
        view.place_menu(*bounds, window, cx)
    });
    div()
        .relative()
        .child(
            design::header_action(
                "agent-more",
                "ellipsis",
                say!(more_ellipsis),
                ladder,
                theme,
                open,
            )
            .menu(menu.is_some()),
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
    modal_overlay("agent-menu-overlay", say!(agent_actions), screen, menu)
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
    let read = view.detail();
    let setup = read.data.ready()?.setup.as_ref()?;
    let standing = setup.standing;
    let agent = menu.agent;
    let acts = standing != identity_role::Standing::Revoked;
    let mut items = Vec::new();
    if acts {
        let (slug, word, toggled) = standing_toggle(agent, standing);
        items.push((slug, word, toggled, false));
    }
    if runs_here(&setup.configured) {
        items.push(("remove", say!(take_back), Arm::Remove(agent), true));
    }
    if acts {
        items.push(("revoke", say!(revoke), Arm::Revoke(agent), true));
    }
    let moved = cx.processor(|view: &mut Agents, index: usize, _, cx| view.move_in_menu(index, cx));
    let popup = design::menu(AGENT_MENU, say!(agent_actions), at, theme)
        .active(menu.active)
        .on_move(moved);
    let popup = items
        .into_iter()
        .fold(popup, |popup, (slug, word, arm, danger)| {
            let run = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.run_menu(arm, window, cx)
            });
            let item = design::menu_item(format!("{AGENT_MENU}/{slug}"), word, ladder, theme, run);
            popup.item(item.when(danger, |item| item.danger()))
        });
    let manages = view.me == Some(setup.manager);
    let Some(visit) = view.photo_editor(agent).filter(|_| manages && acts) else {
        return Some(popup);
    };
    let photo = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
        view.close_menu(window, cx);
        cx.host().visit(visit.clone());
    });
    let item = design::menu_item(
        format!("{AGENT_MENU}/photo"),
        say!(change_photo),
        ladder,
        theme,
        photo,
    );
    Some(popup.item(item))
}

pub(super) fn renaming(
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
                Input::new("agent-rename-name", &view.rename, say!(new_name)),
                theme,
            ))
            .children(unnamed(view, theme))
            .child(
                div()
                    .flex()
                    .gap(space::SM)
                    .child(
                        design::button("agent-rename-cancel", say!(cancel), ladder, theme, cancel)
                            .kind(design::Kind::Outline),
                    )
                    .child(
                        design::button("agent-rename-save", say!(save), ladder, theme, save)
                            .kind(design::Kind::Primary)
                            .busy(view.acting.is_some()),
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
    if !view.claims(setup) {
        return None;
    }
    let claims = Op::ClaimConversations { agent };
    let claimed = claims.clone();
    let press = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.converse(claimed.clone(), cx)
    });
    let claim = design::button(
        "agent-claim",
        say!(claim_who_starts_them),
        ladder,
        theme,
        press,
    );
    let claim = asks(claim.kind(design::Kind::Outline), view, &claims);
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .py(space::SM)
            .child(claim)
            .child(caption(say!(your_policies_decide_it_from), theme)),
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
    let ways: Vec<Way> = {
        let record = view.record();
        let ways = sessions.iter();
        ways.map(|row| Way::of_session(view, &record, row))
            .collect()
    };
    const LABEL: Words = crate::sentences::conversations;
    let list = (List::Conversations, detail.more);
    let rows = ways::listed(view, list, LABEL.said(), ways, cx, theme, ladder);
    let agent = detail.setup.as_ref().map(|setup| setup.agent);
    let actions = agent.filter(|_| detail.may_start).map(|agent| {
        let renew = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.converse(Op::NewThread { agent }, cx)
        });
        let fork = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.converse(Op::ForkThread { agent }, cx)
        });
        let renew = design::button(
            "agent-new-thread",
            say!(new_conversation),
            ladder,
            theme,
            renew,
        );
        let renew = renew.kind(design::Kind::Outline);
        let fork = design::button("agent-fork-thread", say!(fork), ladder, theme, fork);
        let fork = fork.kind(design::Kind::Outline);
        let fork = match current.is_some() {
            true => asks(fork, view, &Op::ForkThread { agent }),
            false => fork.enabled(false),
        };
        div()
            .flex()
            .gap(space::SM)
            .child(asks(renew, view, &Op::NewThread { agent }))
            .child(fork)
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
                        .child(design::heading(
                            "agent-threads",
                            say!(conversations),
                            2,
                            theme,
                        ))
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
