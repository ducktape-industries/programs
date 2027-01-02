//! The first team, the desktop's and the phone's: what Agents offers while harness runs no agent,
//! and the page that sets the team up, its members, what they answer with and its one verb.
use std::sync::{Arc, LazyLock};

use identity_role::{Nature, Standing};
use starting_team::ONBOARDING;
use view::design::{Ladder, space};
use view::faces::{Picture, Wearer};
use view::prelude::*;
use view::{Div, FontWeight, Image, ImageFormat};

use super::model_pick::{Asked, Ids, Named, Picked, parts};
use super::{back, opens_models};
use crate::read::Roster;
use crate::team::State;
use crate::{Agents, Screen};

const TO_BE_MADE: Nature = Nature::Agent {
    standing: Standing::Active,
};

const NO_MODEL: Words = crate::sentences::agent_thinks_with_model_account;

static FACES: LazyLock<Vec<Arc<Image>>> = LazyLock::new(|| {
    let faces = ONBOARDING.members.iter().map(|member| member.face.avatar);
    let held = |face: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Webp, face.to_vec()));
    faces.map(held).collect()
});

fn members() -> Vec<&'static str> {
    let members = ONBOARDING.members.iter();
    members.map(|member| member.name).collect()
}

fn offered_words() -> String {
    say!(set_up_team_network_starts, members = members().join(", "))
}

/// Beside the AI accounts tab it leaves out the press that opens that tab, which holds the one that
/// adds an account.
pub(super) fn empty(
    view: &Agents,
    roster: &Roster,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let words = match (view.me, roster.model_ready) {
        (None, _) => say!(no_agent_runs_on_this).to_owned(),
        (Some(_), true) => offered_words(),
        (Some(_), false) => NO_MODEL.to_owned(),
    };
    let title = match view.roll().unlisted(roster).is_empty() {
        true => say!(no_agents_yet),
        false => say!(no_agents_here),
    };
    let shown = design::empty_state("agents-empty", "bot", title, words, ladder, theme);
    if view.me.is_none() {
        return shown.into_any_element();
    }
    let accounts_beside = view.desktop && view.active_screen() == Screen::Accounts;
    let first = match roster.model_ready {
        true => {
            let start = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_team(cx));
            let button =
                design::button("agents-empty-team", say!(set_up_team), ladder, theme, start);
            Some(sized(button.kind(design::Kind::Primary), ladder))
        }
        false if accounts_beside => None,
        false => opens_models("agents-empty-models".to_owned(), view, theme, ladder)
            .map(|models| sized(models.kind(design::Kind::Primary), ladder)),
    };
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
    let words = say!(create_agent_ellipsis);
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
        .child(design::heading("team-title", say!(set_up_team), 1, theme))
        .child(body(view, cx, theme, ladder).max_w(px(560.)))
        .into_any_element()
}

pub(super) fn body(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> Div {
    let names = members();
    let lead = names.first().copied().unwrap_or(say!(team));
    let intro = say!(agents_each_with_account_of, names = names.len(), lead);
    let rooms: Vec<String> = starting_team::rooms()
        .map(|room| format!("#{room}"))
        .collect();
    let work = say!(
        they_work_in_rooms_which,
        rooms = rooms.join(", "),
        lead,
        room = ONBOARDING.room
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
        needs_no_account: false,
    };
    let set = |view: &mut Agents, picked: Picked, cx: &mut Context<Agents>| {
        view.pick_for_team(picked, cx);
    };
    let answers = parts(view, &asked, set, cx, theme, ladder);
    let faces = FACES.iter().map(Arc::clone);
    let set_up = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| {
        view.set_up_team(cx);
    });
    let cancel = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.back(cx));
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(words(intro, theme, ladder))
        .children(ONBOARDING.members.iter().zip(faces).map(|(member, face)| {
            div()
                .flex()
                .items_center()
                .gap(space::LG)
                .child(design::face(
                    Wearer::new(TO_BE_MADE, member.name, Picture::Drawn(face)),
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
        .child(words(say!(they_all_start_with_settings), theme, ladder))
        .children(answers.map(|part| {
            div()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(div().font_weight(FontWeight::MEDIUM).child(part.label))
                .child(part.held)
        }))
        .child(words(work, theme, ladder))
        .child(words(say!(they_work_for_anyone_who), theme, ladder))
        .children(view.team.problem().map(|problem| {
            super::refusal("team-problem", problem, theme).text_type(ladder.secondary)
        }))
        .child(
            div()
                .flex()
                .gap(space::SM)
                .child(
                    design::button("team-set-up", view.team.verb(), ladder, theme, set_up)
                        .kind(design::Kind::Primary)
                        .turns(State::verbs())
                        .busy(view.team.is_busy())
                        .enabled(model.is_some() && view.team.takes_a_press()),
                )
                .child(
                    design::button("team-cancel", say!(cancel), ladder, theme, cancel)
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
