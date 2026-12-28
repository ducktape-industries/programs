//! The first team, the desktop's and the phone's: what Agents offers while harness runs no agent,
//! and the page that sets the team up, its members, what they answer with and its one verb.
use identity_contract::{Being, Standing};
use starting_team::ONBOARDING;
use view::design::{Ladder, space};
use view::faces::{Picture, Wearer};
use view::prelude::*;
use view::{Div, FontWeight};

use super::model_pick::{Asked, Ids, Named, Picked, parts};
use super::{back, opens_models};
use crate::Agents;
use crate::read::Roster;
use crate::team::{State, TITLE};

const TO_BE_MADE: Being = Being::Agent {
    standing: Standing::Active,
};

const NOBODY: &str = "Harness runs no agent on this network. A manager creates one here; people then talk to it in chat.";
const STARTS_WITH: &str =
    "They all start with the settings below. Change each one later in its own Setup.";
const USES_COMPUTERS: &str = "They work for anyone who writes to them, and may use your computers for whatever all your agents may, the ones you add later too. Nodes shows what that is. They can also restart the node on any computer of yours. If that computer alone runs the network, the network stops for those few seconds.";
const NO_MODEL: &str = "An agent thinks with a model account, and this network has none ready yet. Add one in Models, then set up the team here.";

fn members() -> Vec<&'static str> {
    let members = ONBOARDING.members.iter();
    members.map(|member| member.name).collect()
}

fn offered_words() -> String {
    format!(
        "Set up the team a network starts with: {}. Or make one agent of your own. People talk to them in chat.",
        members().join(", ")
    )
}

pub(super) fn empty(
    view: &Agents,
    roster: &Roster,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let words = match (view.me, roster.model_ready) {
        (None, _) => NOBODY.to_owned(),
        (Some(_), true) => offered_words(),
        (Some(_), false) => NO_MODEL.to_owned(),
    };
    let shown = design::empty_state("agents-empty", "bot", "No agents yet", words, ladder, theme);
    if view.me.is_none() {
        return shown.into_any_element();
    }
    let first = match roster.model_ready {
        true => {
            let start = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_team(cx));
            let button = design::button("agents-empty-team", TITLE, ladder, theme, start);
            Some(sized(button.kind(design::Kind::Primary), ladder))
        }
        false => opens_models("agents-empty-models".to_owned(), &view.chain, theme, ladder)
            .map(|models| sized(models.kind(design::Kind::Primary), ladder)),
    };
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
    let words = "Create an agent…";
    let create = design::button("agents-empty-create", words, ladder, theme, create);
    let create = sized(create.kind(design::Kind::Outline), ladder);
    shown
        .child(
            div()
                .mt(space::SM)
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(space::SM)
                .children(first)
                .child(create),
        )
        .into_any_element()
}

fn sized<F>(button: design::Button<F>, ladder: &Ladder) -> AnyElement
where
    F: Fn(&ClickEvent, &mut view::Window, &mut App) + 'static,
{
    match ladder.touch {
        true => button.small().into_any_element(),
        false => button.into_any_element(),
    }
}

pub(super) fn render(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .child(
            div()
                .flex()
                .child(back("team-back", view.parent_name(), cx, theme, ladder)),
        )
        .child(design::heading("team-title", TITLE, 1, theme))
        .child(body(view, cx, theme, ladder).max_w(px(560.)))
        .into_any_element()
}

pub(super) fn body(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    let names = members();
    let lead = names.first().copied().unwrap_or("the team");
    let intro = format!(
        "{}, each with an account of its own. {lead} manages the accounts.",
        design::plural(names.len() as u64, "agent", "agents")
    );
    let rooms: Vec<String> = starting_team::rooms()
        .map(|room| format!("#{room}"))
        .collect();
    let work = format!(
        "They work in {}, which open if they are not here yet. {lead} writes to you first, in #{}.",
        rooms.join(" and "),
        ONBOARDING.room
    );
    let (provider, model) = (view.team_provider(), view.team_model());
    let asked = Asked {
        ids: Ids {
            provider: "team-provider",
            model: "team-model",
            thinking: "team-thinking",
        },
        provider: provider.as_deref(),
        model: Named::Chosen(model.as_deref()),
        thinking: view.team.thinking,
    };
    let set = |view: &mut Agents, picked: Picked, cx: &mut Context<Agents>| {
        view.pick_for_team(picked, cx);
    };
    let answers = parts(view, &asked, set, cx, theme, ladder);
    let sending = view.team.sending.is_some();
    let set_up = cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| {
        view.set_up_team(window.locale(), cx);
    });
    let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.back(cx));
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(words(intro, theme, ladder))
        .children(ONBOARDING.members.iter().map(|member| {
            div()
                .flex()
                .items_center()
                .gap(space::LG)
                .child(design::face(
                    Wearer::new(TO_BE_MADE, member.name, Picture::Unset),
                    ladder.avatar,
                    theme,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().font_weight(FontWeight::MEDIUM).child(member.name))
                        .child(words(member.about, theme, ladder)),
                )
        }))
        .child(words(STARTS_WITH, theme, ladder))
        .children(answers.map(|part| {
            div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(div().font_weight(FontWeight::MEDIUM).child(part.label))
                .child(part.held)
        }))
        .child(words(work, theme, ladder))
        .child(words(USES_COMPUTERS, theme, ladder))
        .children(view.team.problem.clone().map(|problem| {
            super::refusal("team-problem", problem, theme).text_type(ladder.secondary)
        }))
        .child(
            div()
                .flex()
                .gap(space::SM)
                .child(
                    design::button("team-set-up", view.team.verb(), ladder, theme, set_up)
                        .kind(design::Kind::Primary)
                        .turns(State::VERBS)
                        .busy(sending)
                        .enabled(model.is_some()),
                )
                .child(
                    design::button("team-cancel", "Cancel", ladder, theme, cancel)
                        .kind(design::Kind::Outline),
                ),
        )
}

fn words(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words.into())
}
