//! A conversation's page under a finger, named for its agent, with what it uses over it and what is
//! done to the conversation in a sheet from its title row.
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use super::parts::actions;
use crate::read::Transcript;
use crate::ui::conversation;
use crate::words::{all_tokens, closes, conversation_label, is_uncounted};
use crate::{Agents, Arm, Screen, Sheet, links};

pub(super) fn page(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const PAGE: &str = "conversation-page";
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(PAGE, move |view, _, cx| {
        let agent = {
            let record = view.record();
            let lead = record.lead().map(|(_, bearing)| bearing.row.agent);
            lead.or_else(|| Some(view.subject_lead()?.agent))
        };
        let agent = agent.map(|agent| view.agent_name(agent));
        let page = super::page(
            PAGE,
            agent.unwrap_or_else(|| say!(conversation).to_owned()),
            view,
            cx,
            &theme,
            &ladder,
        );
        let sheet = view.conversation_read().map(|_| {
            let id = "thread-actions";
            actions(id, Sheet::Thread, cx, &theme, &ladder)
        });
        let page = match sheet {
            Some(sheet) => page.trailing(sheet),
            None => page,
        };
        page.child(conversation::page(cx, &theme, &ladder))
    });
    page.into_any_element()
}

pub(super) fn usage(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const PAGE: &str = "usage-page";
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(PAGE, move |view, _, cx| {
        let page = super::page(PAGE, say!(usage_and_context), view, cx, &theme, &ladder);
        page.child(conversation::used::page(cx, &theme, &ladder))
    });
    page.into_any_element()
}

fn short_link(link: &str) -> String {
    match link
        .strip_prefix("duck://")
        .and_then(|rest| rest.split_once('/'))
    {
        Some((_, tail)) => format!("duck://…/{tail}"),
        None => link.to_owned(),
    }
}

pub(super) fn sheet(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    match view.sheet? {
        Sheet::Record => Some(conversation::picks_sheet(view, cx, theme, ladder)),
        Sheet::Thread => {
            let shown = view.transcript()?;
            Some(actions_sheet(view, &shown, cx, theme, ladder))
        }
        Sheet::Agent => None,
    }
}

fn actions_sheet(
    view: &Agents,
    shown: &Transcript,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let called = view.called();
    let row = &shown.thread;
    let id = row.id;
    let manages = view.me == Some(row.manager);
    let dismiss = cx.listener(|view: &mut Agents, _: &(), _, cx| view.show_sheet(None, cx));
    let head = design::sheet_head("thread-sheet-head", theme)
        .child(
            div()
                .text_type(ladder.title)
                .child(conversation_label(row, called)),
        )
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(say!(
                    agent_frames_opened_at_block,
                    agent = view.agent_name(row.agent),
                    frames = row.frames,
                    opened = row.opened
                )),
        );
    let body = match view.arming == Some(Arm::Close(id)) {
        true => {
            let confirm = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.act(Arm::Close(id), cx)
            });
            let cancel = cx
                .listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
            confirm_card(
                "thread-closing",
                closes(shown),
                design::form_verbs(
                    design::button("thread-close-cancel", say!(cancel), ladder, theme, cancel)
                        .kind(design::Kind::Quiet),
                    design::button(
                        "thread-close-confirm",
                        say!(close_conversation),
                        ladder,
                        theme,
                        confirm,
                    )
                    .kind(design::Kind::Primary)
                    .busy(view.acting.is_some()),
                ),
                theme,
                ladder,
            )
            .into_any_element()
        }
        false => {
            let opening = shown.opening.as_ref();
            let opened = opening.and_then(|opening| opening.offered(&view.chain));
            let link = links::work_link(&view.chain, row.agent, &row.place);
            let usage = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.enter(Screen::Usage(id), cx)
            });
            let arm = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
                view.arm(Arm::Close(id), window, cx)
            });
            let total = all_tokens(&shown.tally.usage);
            let spent = match is_uncounted(shown) {
                true => say!(tokens_not_recorded).to_owned(),
                false => say!(total_tokens, total),
            };
            div()
                .flex()
                .flex_col()
                .children(opened.map(|(label, link)| {
                    design::sheet_row(
                        "thread-sheet-open",
                        label,
                        ladder,
                        theme,
                        move |_, _, cx: &mut App| cx.host().open_link(&link),
                    )
                    .icon("message-square")
                }))
                .children(link.map(|link| {
                    let copied = link.clone();
                    let copy = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                        view.copy(copied.clone(), cx)
                    });
                    design::sheet_row("thread-sheet-copy", say!(copy_link), ladder, theme, copy)
                        .icon("link")
                        .done(say!(link_copied), view.answers.of(&link, cx))
                        .hint(short_link(&link))
                }))
                .child(
                    design::sheet_row(
                        "thread-sheet-usage",
                        say!(usage_and_context),
                        ladder,
                        theme,
                        usage,
                    )
                    .icon("info")
                    .hint(spent),
                )
                .when(manages && !row.closed, |rows| {
                    rows.child(
                        design::sheet_row(
                            "thread-sheet-close",
                            say!(close_conversation),
                            ladder,
                            theme,
                            arm,
                        )
                        .icon("x")
                        .hint(say!(second_press_confirms))
                        .danger(),
                    )
                })
                .into_any_element()
        }
    };
    design::sheet("thread-sheet", say!(conversation_actions), ladder, theme)
        .on_dismiss(dismiss)
        .child(
            div()
                .flex()
                .flex_col()
                .pb(space::BLOCK)
                .child(head)
                .child(body),
        )
        .into_any_element()
}

fn confirm_card(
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
