//! The vote on the sheet, for a reader who votes: what a press about to
//! enact asks first, what the last vote did, the motions that wait, and
//! the scheduled changes and who made each. `render` reads the state and
//! changes nothing; presses land in `voting.rs`.
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};

use crate::web::{self, State};
use crate::{Nodes, voting, words};
use view::design::Ladder;

pub(crate) fn confirm(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let asked = &view.voting.confirming;
    if asked.is_empty() {
        return None;
    }
    let asked = asked.iter().map(|asked| {
        div()
            .font_weight(view::FontWeight::MEDIUM)
            .child(asked.words.clone())
    });
    let yes = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.confirm(cx));
    let no = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.hold(cx));
    Some(
        div()
            .id("nodes-confirm")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .p(design::space::MD)
            .border_1()
            .border_color(theme.warning)
            .bg(theme.warning_soft)
            .child(
                div()
                    .flex_1()
                    .min_w(px(240.))
                    .flex()
                    .flex_col()
                    .gap(design::space::XXS)
                    .children(asked)
                    .child(
                        div()
                            .text_size(design::text::SECONDARY)
                            .child(words::ENACTS_NOW),
                    ),
            )
            .child(
                design::button(
                    "nodes-confirm-yes",
                    words::VOTE_AND_ENACT,
                    ladder,
                    theme,
                    yes,
                )
                .kind(Kind::Primary),
            )
            .child(
                design::button("nodes-confirm-no", words::NOT_NOW, ladder, theme, no)
                    .kind(Kind::Outline),
            ),
    )
}

pub(crate) fn outcome(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let outcome = view.voting.outcome.as_ref()?;
    let (text, color, background) = match outcome {
        Ok(text) => (text.clone(), theme.foreground, theme.surface),
        Err(text) => (text.clone(), theme.danger, theme.danger_soft),
    };
    let dismiss = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.dismiss_outcome(cx));
    Some(
        div()
            .id("nodes-outcome")
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .min_h(design::size::CONTROL)
            .bg(background)
            .text_color(color)
            .text_size(design::text::SECONDARY)
            .child(div().flex_1().child(text))
            .child(design::icon_button(
                "nodes-outcome-dismiss",
                design::icon("x", ladder.icon),
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}

pub(crate) fn sections(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Memo> {
    if !view.voting.votes() {
        return None;
    }
    let (theme, ladder) = (*theme, *ladder);
    Some(cx.part("nodes-vote", move |view, _, cx| {
        div()
            .id("nodes-vote")
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .child(pending(view, cx, &theme, &ladder))
            .child(scheduled(view, cx, &theme, &ladder))
            .children(web_access(view, cx, &theme, &ladder))
            .child(quiet(
                "nodes-change-elsewhere",
                words::CHANGE_ELSEWHERE,
                &theme,
            ))
    }))
}

fn line(id: impl Into<ElementId>, title: String, caption: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(design::space::MD)
        .gap_y(design::space::XXS)
        .py(design::space::XXS)
        .min_h(design::size::CONTROL + design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .text_size(design::text::SECONDARY)
        .child(div().flex_1().min_w(px(200.)).child(title))
        .child(div().text_color(theme.muted).child(caption))
}

fn pending(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> Div {
    let voting = &view.voting;
    let lines: Vec<AnyElement> = match &*voting.motions {
        Loadable::Ready(motions) | Loadable::Reloading(motions, _)
            if motions.waiting.is_empty() =>
        {
            vec![quiet("nodes-motions-none", words::NO_MOTION, theme)]
        }
        Loadable::Ready(motions) | Loadable::Reloading(motions, _) => motions
            .waiting
            .iter()
            .enumerate()
            .map(|(index, waiting)| {
                let caption = words::waiting_caption(voting, waiting, motions.needed);
                let title = match &waiting.motion {
                    Some(motion) => voting.words(motion),
                    None => words::UNREAD_MOTION.to_owned(),
                };
                let row = line(
                    ElementId::Name(format!("nodes-motion-{index}").into()),
                    title,
                    caption,
                    theme,
                );
                let open = (waiting.motion.as_ref()).filter(|motion| voting.uncast(motion) > 0);
                let press = open.cloned().map(|motion| {
                    let vote = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
                        view.press(motion.clone(), cx)
                    });
                    design::button(
                        ElementId::Name(format!("nodes-motion-vote-{index}").into()),
                        words::VOTE,
                        ladder,
                        theme,
                        vote,
                    )
                    .kind(Kind::Primary)
                    .small()
                    .enabled(voting.pressable())
                });
                row.children(press).into_any_element()
            })
            .collect(),
        Loadable::Failed(refusal) => vec![quiet(
            "nodes-motions-refused",
            design::sentence(refusal),
            theme,
        )],
        Loadable::Idle | Loadable::Loading(_) => vec![
            design::waiting("nodes-motions-loading", words::READING_MOTIONS, theme)
                .py(design::space::XXS)
                .into_any_element(),
        ],
    };
    div()
        .flex()
        .flex_col()
        .child(head(
            "nodes-motions",
            words::MOTIONS,
            words::WAITING,
            ladder,
            theme,
        ))
        .children(lines)
}

fn scheduled(view: &Nodes, cx: &mut Context<Nodes>, theme: &Theme, ladder: &Ladder) -> Div {
    let voting = &view.voting;
    let names = view.accounts.names();
    let entries = voting.entries();
    let lines: Vec<AnyElement> = match &*voting.scheduled {
        Loadable::Ready(schedule) | Loadable::Reloading(schedule, _) => {
            let changes = view.scheduled().unwrap_or_default();
            if changes.is_empty() {
                vec![quiet("nodes-scheduled-none", words::NO_CHANGE, theme)]
            } else {
                let tip = view.tip();
                let status = tip.status.ready();
                changes
                    .into_iter()
                    .enumerate()
                    .map(|(index, change)| {
                        let caption = words::scheduled_caption(change, schedule, names, status);
                        let row = line(
                            ElementId::Name(format!("nodes-scheduled-{index}").into()),
                            voting::scheduled_words(change.height, &change.change, entries),
                            caption,
                            theme,
                        );
                        let change = change.clone();
                        let press = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
                            view.press_cancel(&change, cx)
                        });
                        row.child(
                            design::button(
                                ElementId::Name(format!("nodes-scheduled-cancel-{index}").into()),
                                words::PROPOSE_CANCEL,
                                ladder,
                                theme,
                                press,
                            )
                            .kind(Kind::Outline)
                            .small()
                            .enabled(voting.pressable()),
                        )
                        .into_any_element()
                    })
                    .collect()
            }
        }
        Loadable::Failed(refusal) => vec![quiet(
            "nodes-scheduled-refused",
            design::sentence(refusal),
            theme,
        )],
        Loadable::Idle | Loadable::Loading(_) => vec![
            design::waiting("nodes-scheduled-loading", words::READING_SCHEDULE, theme)
                .py(design::space::XXS)
                .into_any_element(),
        ],
    };
    div()
        .flex()
        .flex_col()
        .child(head("nodes-scheduled", words::SCHEDULED, "", ladder, theme))
        .children(lines)
}

fn web_access(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let voting = &view.voting;
    web::runs(voting.entries())?;
    let shown: AnyElement = match &*voting.web {
        Loadable::Ready(now) | Loadable::Reloading(now, _) => {
            let (state, means, press) = match now.state {
                State::On => (words::ON, words::WEB_IS_ON, words::TURN_OFF),
                State::NeedsNode => (words::NEEDS_NODE, words::WEB_NEEDS_NODE, words::TURN_OFF),
                State::Off => (words::OFF, words::WEB_IS_OFF, words::TURN_ON),
                State::NeedsUpdate => (words::OFF, words::WEB_NEEDS_UPDATE, words::TURN_ON),
                State::PageTooOld => (words::OFF, words::WEB_PAGE_TOO_OLD, words::TURN_ON),
            };
            let turn = now.turn.clone();
            let turns = !turn.is_empty();
            let turn = cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| {
                view.press_asked(turn.clone(), cx)
            });
            let turn = design::button("nodes-web-turn", press, ladder, theme, turn)
                .kind(Kind::Outline)
                .small()
                .enabled(voting.pressable());
            line("nodes-web-state", means.to_owned(), state.to_owned(), theme)
                .children(turns.then_some(turn))
                .into_any_element()
        }
        Loadable::Failed(refusal) => quiet("nodes-web-refused", design::sentence(refusal), theme),
        Loadable::Idle | Loadable::Loading(_) => {
            design::waiting("nodes-web-loading", words::READING_WEB, theme)
                .py(design::space::XXS)
                .into_any_element()
        }
    };
    Some(
        div()
            .flex()
            .flex_col()
            .child(head("nodes-web", words::WEB, "", ladder, theme))
            .child(shown)
            .child(quiet("nodes-web-services", words::WEB_SERVICES, theme))
            .child(quiet("nodes-web-computers", words::WEB_COMPUTERS, theme))
            .child(quiet("nodes-web-agents", words::WEB_AGENTS, theme)),
    )
}

fn head(
    id: &'static str,
    title: &'static str,
    aside: &'static str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::MD)
        .pb(design::space::XS)
        .role(Role::Heading)
        .aria_level(2)
        .child(design::row_title(title, ladder, theme))
        .child(design::quiet(aside, theme))
}

fn quiet(id: &'static str, text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    design::quiet(text, theme)
        .id(id)
        .py(design::space::XXS)
        .into_any_element()
}
