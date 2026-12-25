//! A conversation's column: its summary, then a row a recorded frame with its sender and payload,
//! and one for the reply forming. A frame's row is drawn from `Recorded` alone, so that what is said
//! or written next draws none of those above it.
use std::collections::BTreeSet;
use std::rc::Rc;

use harness_contract::{Body, Forming, Frame, Partial, Said};
use view::accesskit::Action;
use view::design::Ladder;
use view::design::{fonts, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};

use super::{copy_chip, flow, fold, opened};
use crate::read::Transcript;
use crate::results::Kept;
use crate::talk::Talk;
use crate::timeline;
use crate::unseen::answered;
use crate::words::{
    author, flow_failed, flow_words, frame_meta, mentions, size_words, stop_words, usage_words,
};
use crate::{Agents, Sheet};

const COLUMN: &str = "thread-column";
const SUMMARY: &str = "thread-summary";
const FORMING: &str = "thread-partial";

/// What stands above the frames, as a pointer's screen or a finger's lays it.
pub(super) type Summary = fn(&Agents, &Transcript, &mut Context<Agents>, &Theme, &Ladder) -> Div;

pub(super) fn conversation(
    summary: Summary,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(COLUMN, move |view, _, cx| {
        let told = view.transcript().map(|shown| {
            let answered = answered(&shown, &view.agent_name(shown.thread.agent));
            let place = format!("thread-told-{}", shown.thread.id);
            view.told_of_an_answer.tells(place, answered, cx)
        });
        div()
            .id(COLUMN)
            .relative()
            .children(told)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .when(!ladder.touch, |column| column.gap(space::BLOCK))
            .child(summarized(summary, cx, &theme, &ladder))
            .children(refused(view, cx, &theme, &ladder))
            .children(transcript(view, cx, &theme, &ladder))
    })
}

fn summarized(summary: Summary, cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(SUMMARY, move |view, _, cx| {
        let shown = view.transcript();
        let shown = shown.map(|shown| summary(view, &shown, cx, &theme, &ladder));
        div()
            .id(SUMMARY)
            .max_h(view::relative(0.5))
            .min_h_0()
            .overflow_y_scroll()
            .children(shown)
    })
}

/// Why the frames on screen were not read.
fn refused(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let why = design::sentence(view.talk()?.unread.as_ref()?);
    let retry = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.read_again(cx));
    Some(design::refused("thread-unread", why, ladder, theme, retry))
}

fn transcript(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement + use<>> {
    let (theme, ladder) = (*theme, *ladder);
    let rows = view.talk()?.rows.clone();
    let frames = list(
        "thread-transcript",
        rows,
        cx.processor(move |view, index: usize, _window, cx| {
            row(view, index as u64 + 1, cx, &theme, &ladder)
        }),
    );
    Some(
        frames
            .with_sizing_behavior(ListSizingBehavior::Auto)
            .flex_1()
            .min_h(px(0.))
            .w_full(),
    )
}

fn row(
    view: &Agents,
    seq: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(talk) = view.talk() else {
        return div().into_any_element();
    };
    let Some(shown) = talk.shown() else {
        return div().into_any_element();
    };
    if seq > shown.thread.frames {
        let agent = view.agent_name(shown.thread.agent);
        return forming(&talk, agent, cx, theme, ladder).into_any_element();
    }
    talk.drew(seq);
    let Some(frame) = shown.frame(seq) else {
        return match talk.unread {
            Some(_) => unread(seq, theme, ladder),
            None => reading(seq, theme, ladder),
        };
    };
    let (theme, ladder) = (*theme, *ladder);
    let recorded = Recorded::of(view, &talk, shown, frame, cx);
    let id = SharedString::from(format!("entry-{seq}"));
    let drawn = cx.memo(id, recorded.clone(), move |_, _, cx| {
        entry_row(&recorded, cx, &theme, &ladder)
    });
    drawn.into_any_element()
}

fn forming(
    talk: &Talk,
    agent: String,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder, forming) = (*theme, *ladder, talk.forming.clone());
    cx.memo(
        FORMING,
        (talk.id, agent.clone()),
        move |_, _, _| match &forming.get().partial {
            Some(partial) => partial_row(partial, &agent, &theme, &ladder).into_any_element(),
            None => div().into_any_element(),
        },
    )
}

/// All that a frame's row is drawn from: it is drawn again only as some of it moves.
#[derive(Clone, PartialEq)]
struct Recorded {
    frame: Rc<Frame>,
    by: String,
    /// What was said to the agent, with whom it mentions by name.
    words: Option<String>,
    /// What the blob its result is kept as says.
    result: Option<Kept>,
    /// The size of what it left out of the model's view.
    withheld: Option<u64>,
    /// Its thoughts that are unfolded.
    unfolded: BTreeSet<usize>,
    answer: Option<u64>,
}

impl Recorded {
    fn of(view: &Agents, talk: &Talk, shown: &Transcript, frame: &Rc<Frame>, cx: &App) -> Recorded {
        let (seq, called) = (frame.seq, view.called());
        let heard = || Some(mentions(&frame.body.text(), called));
        #[allow(deprecated)]
        let (by, words) = match &frame.body {
            Body::Post { author: who, text } | Body::Light { author: who, text } => {
                (author(who, called), Some(mentions(text, called)))
            }
            Body::Heard { items } => {
                let first = items.first().map(|told| &told.envelope.author);
                let by = author(first.unwrap_or(&program::Principal::Root), called);
                (by, heard())
            }
            Body::Harness { .. } => (author(&program::Principal::Root, called), heard()),
            Body::Turn { .. } => (view.agent_name(shown.thread.agent), None),
            Body::Compaction { .. } | Body::Notice { .. } => ("harness".to_owned(), None),
            Body::Result { tool, .. }
            | Body::Read { tool, .. }
            | Body::Receipt { tool, .. }
            | Body::Arrived { tool, .. }
            | Body::Refused { tool, .. } => (tool.clone(), None),
        };
        let result = match &frame.body {
            Body::Read { blob, .. } => Some(talk.results.get(blob)),
            _ => None,
        };
        let said = match &frame.body {
            Body::Turn { said, .. } => said.len(),
            _ => 0,
        };
        let is_unfolded = |index: &usize| opened(view, &thought(seq, *index), false);
        let mut withheld = shown.withheld.iter();
        Recorded {
            frame: frame.clone(),
            by,
            words,
            result,
            withheld: withheld
                .find(|withheld| withheld.seq == seq)
                .map(|withheld| withheld.size),
            unfolded: (0..said).filter(is_unfolded).collect(),
            answer: view.answers.of(&frame_meta(frame), cx),
        }
    }
}

fn thought(seq: u64, index: usize) -> String {
    format!("thinking-{seq}-{index}")
}

fn unread(seq: u64, theme: &Theme, ladder: &Ladder) -> AnyElement {
    design::quiet("Not read", theme)
        .id(SharedString::from(format!("entry-{seq}-unread")))
        .text_type(ladder.caption)
        .px(space::SM)
        .py(space::XS)
        .into_any_element()
}

fn reading(seq: u64, theme: &Theme, ladder: &Ladder) -> AnyElement {
    super::placeholders::words(format!("entry-{seq}-reading"), theme, ladder)
        .px(space::SM)
        .py(space::XS)
        .into_any_element()
}

fn small(words: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    flow()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(words.into())
}

fn opens_its_facts(entry: Stateful<Div>, seq: u64, cx: &mut Context<Agents>) -> Stateful<Div> {
    let shows = move |view: &mut Agents, cx: &mut Context<Agents>| {
        view.show_sheet(Some(Sheet::Frame(seq)), cx);
    };
    let held = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| shows(view, cx));
    let keys = cx.listener(move |view: &mut Agents, event: &KeyDownEvent, window, cx| {
        if window.key_from_inside() {
            return;
        }
        let asks = event.keystroke.key == "enter" || design::asks_for_menu(&event.keystroke);
        if asks {
            shows(view, cx);
        }
    });
    let asked = cx.listener(move |view: &mut Agents, _: &(), _, cx| shows(view, cx));
    entry
        .focusable()
        .on_aux_click(held)
        .on_key_down(keys)
        .on_a11y_action(Action::Click, move |_, window, app| asked(&(), window, app))
}

fn entry(
    seq: u64,
    (by, what, time): (String, String, u64),
    meta: Option<AnyElement>,
    held: impl IntoElement,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let heard = design::heard([by.clone(), what.clone(), design::clock(time)]);
    let head = said_by(by, what, time, theme, ladder);
    div()
        .id(SharedString::from(format!("entry-{seq}")))
        .role(Role::Group)
        .aria_label(heard)
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XS)
        .px(match ladder.touch {
            true => space::BLOCK,
            false => space::SM,
        })
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .when(ladder.touch, |entry| {
            opens_its_facts(entry.min_h(ladder.hit), seq, cx)
        })
        .child(byline().children(head).child(div().flex_1()).children(meta))
        .child(held)
}

fn byline() -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap(space::SM)
}

fn said_by(
    name: String,
    what: String,
    time: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    vec![
        flow()
            .font_weight(FontWeight::MEDIUM)
            .child(name)
            .into_any_element(),
        small(what, theme, ladder).into_any_element(),
        small(design::clock(time), theme, ladder).into_any_element(),
    ]
}

fn entry_row(
    recorded: &Recorded,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let frame: &Frame = &recorded.frame;
    let seq = frame.seq;
    #[allow(deprecated)]
    let (what, held) = match &frame.body {
        Body::Post { .. } | Body::Light { .. } | Body::Heard { .. } | Body::Harness { .. } => {
            let words = div()
                .min_w_0()
                .w_full()
                .whitespace_normal()
                .children(recorded.words.clone());
            (role(&frame.body).to_owned(), words)
        }
        Body::Turn {
            said, stop, usage, ..
        } => {
            let saids = said
                .iter()
                .enumerate()
                .map(|(index, said)| {
                    let open = recorded.unfolded.contains(&index);
                    said_block((seq, index, open), said, cx, theme, ladder)
                })
                .collect::<Vec<_>>();
            let usage = (!ladder.touch).then(|| {
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(usage_words(usage))
            });
            let held = div()
                .min_w_0()
                .w_full()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(saids)
                .children(usage);
            (format!("Assistant · {}", stop_words(*stop)), held)
        }
        Body::Compaction { .. } => {
            let text = wrapped_mono(&frame.body.text(), theme, ladder);
            ("System · summary".to_owned(), text)
        }
        Body::Notice { .. } => {
            let text = flow().child(frame.body.text());
            ("System · notice".to_owned(), text)
        }
        Body::Result { call, .. } => came(recorded, "result", call, cx, theme, ladder),
        Body::Refused { call, .. } => came(recorded, "refused", call, cx, theme, ladder),
        Body::Receipt { call, .. } => came(recorded, "accepted", call, cx, theme, ladder),
        Body::Arrived { call, .. } | Body::Read { call, .. } => {
            came(recorded, "arrived", call, cx, theme, ladder)
        }
    };
    let head = (recorded.by.clone(), what, frame.time);
    let meta = (!ladder.touch).then(|| {
        let chip = SharedString::from(format!("meta-{seq}"));
        copy_chip(chip, frame_meta(frame), recorded.answer, cx, theme, ladder).into_any_element()
    });
    let is_notice = matches!(frame.body, Body::Notice { .. });
    entry(seq, head, meta, held, cx, theme, ladder).when(is_notice, |row| row.bg(theme.danger_soft))
}

/// Who a frame said to the agent is from, as the conversation tells it.
#[allow(deprecated)]
fn role(body: &Body) -> &'static str {
    match body {
        Body::Harness { .. }
        | Body::Post {
            author: program::Principal::Root,
            ..
        }
        | Body::Light {
            author: program::Principal::Root,
            ..
        } => "System",
        _ => "User",
    }
}

fn came(
    recorded: &Recorded,
    what: &str,
    call: &str,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> (String, Div) {
    let result = result_part(recorded, cx, theme, ladder);
    (format!("System · {what} · {call}"), result)
}

fn said_block(
    (seq, index, open): (u64, usize, bool),
    said: &Said,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match said {
        Said::Text(text) => div()
            .min_w_0()
            .w_full()
            .whitespace_normal()
            .child(text.clone())
            .into_any_element(),
        Said::Thinking { text, .. } => {
            let line = fold(
                thought(seq, index),
                open,
                small("Thinking", theme, ladder),
                Some(design::plural(text.chars().count() as u64, "char", "chars")),
                cx,
                theme,
                ladder,
            );
            div()
                .flex()
                .flex_col()
                .child(line)
                .when(open, |thinking| {
                    thinking.child(flow().text_color(theme.muted).child(text.clone()))
                })
                .into_any_element()
        }
        Said::RedactedThinking(_) => small("Thinking, redacted", theme, ladder).into_any_element(),
        Said::ToolUse { id, name, input } => super::payload::row(
            format!("call-{seq}-{index}"),
            format!("Tool call · {name} · {id}"),
            super::payload::Raw::Text(input),
            false,
            cx,
            theme,
            ladder,
        ),
        Said::Cited { text, citations } => {
            let sources = timeline::cited_sources(citations);
            let named = (!sources.is_empty())
                .then(|| small(format!("Sources: {}", sources.join(", ")), theme, ladder));
            div()
                .flex()
                .flex_col()
                .child(flow().child(text.clone()))
                .children(named)
                .into_any_element()
        }
        Said::ServerToolUse { id, name, input } => super::payload::row(
            format!("server-call-{seq}-{index}"),
            format!("Server tool call · {name} · {id}"),
            super::payload::Raw::Text(input),
            false,
            cx,
            theme,
            ladder,
        ),
        Said::ServerToolResult(block) => super::payload::row(
            format!("server-result-{seq}-{index}"),
            "Server tool result".into(),
            super::payload::Raw::Text(block),
            false,
            cx,
            theme,
            ladder,
        ),
    }
}

fn result_part(
    recorded: &Recorded,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let frame: &Frame = &recorded.frame;
    let read = match &frame.body {
        Body::Read { blob, .. } => Some(*blob),
        _ => None,
    };
    let (text, failed, refused, sized) = match &frame.body {
        Body::Result { text, failed, .. } => (text.clone(), *failed, false, true),
        Body::Read { .. } => {
            let kept = recorded.result.as_ref().unwrap_or(&Kept::Reading);
            (kept.words().to_owned(), kept.failed(), false, kept.landed())
        }
        Body::Refused { problem, .. } => (problem.clone(), true, true, false),
        Body::Arrived { text, failed, .. } => (text.clone(), *failed, false, true),
        Body::Receipt { .. } => (frame.body.text(), false, false, true),
        _ => (String::new(), false, false, false),
    };
    let withheld = recorded.withheld.map(|size| {
        design::badge(
            SharedString::from(format!("frame-{}-withheld", frame.seq)),
            format!("Read in parts · {}", design::plural(size, "byte", "bytes")),
            ladder,
            theme.agent,
            theme.agent_soft,
        )
    });
    let label = match (refused, sized, failed) {
        (true, _, _) => "Refused".to_owned(),
        (false, false, true) => "Failed result".to_owned(),
        (false, false, false) => "Result".to_owned(),
        (false, true, true) => format!("Failed result · {}", size_words(&text)),
        (false, true, false) => format!("Result · {}", size_words(&text)),
    };
    div()
        .min_w_0()
        .w_full()
        .flex()
        .flex_col()
        .gap(space::XS)
        .when(failed, |body| body.text_color(theme.danger))
        .children(withheld)
        .child(super::payload::row(
            format!("result-{}", frame.seq),
            label,
            match read {
                Some(blob) => super::payload::Raw::Read(&text, blob),
                None => super::payload::Raw::Text(&text),
            },
            failed,
            cx,
            theme,
            ladder,
        ))
}

fn partial_row(
    partial: &Partial,
    agent: &str,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let forming = match partial.forming {
        Forming::Kept { .. } => partial.said.len().checked_sub(1),
        Forming::Nothing | Forming::Skipped { .. } => None,
    };
    let (words, so_far) = flow_words(partial);
    let blocks = partial.said.iter().enumerate().map(|(index, said)| {
        let key = format!("partial-{index}");
        partial_block(key, said, forming == Some(index), theme, ladder)
    });
    let head = byline()
        .child(
            flow()
                .font_weight(FontWeight::MEDIUM)
                .child(agent.to_owned()),
        )
        .child(
            small(words, theme, ladder)
                .when(flow_failed(partial), |words| words.text_color(theme.danger)),
        )
        .child(small(
            "Assistant · streaming · not recorded yet",
            theme,
            ladder,
        ));
    div()
        .id("thread-partial")
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XS)
        .px(match ladder.touch {
            true => space::BLOCK,
            false => space::SM,
        })
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(head)
        .children(blocks)
        .children(so_far.map(|so_far| small(so_far, theme, ladder)))
}

fn partial_block(
    key: String,
    said: &Said,
    _forming: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match said {
        Said::Text(text) | Said::Cited { text, .. } => flow()
            .id(SharedString::from(key))
            .child(text.clone())
            .into_any_element(),
        Said::ServerToolResult(block) => wrapped_mono(block, theme, ladder)
            .id(SharedString::from(key))
            .into_any_element(),
        Said::Thinking { text, .. } => div()
            .id(SharedString::from(key))
            .flex()
            .flex_col()
            .child(small("Thinking", theme, ladder))
            .child(flow().text_color(theme.muted).child(text.clone()))
            .into_any_element(),
        Said::RedactedThinking(_) => small("Thinking, redacted", theme, ladder).into_any_element(),
        Said::ToolUse { id, name, input } | Said::ServerToolUse { id, name, input } => div()
            .id(SharedString::from(key))
            .child(small(format!("Tool call · {name} · {id}"), theme, ladder))
            .child(wrapped_mono(input, theme, ladder))
            .into_any_element(),
    }
}

fn wrapped_mono(text: &str, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .min_w_0()
        .w_full()
        .whitespace_normal()
        .p(space::SM)
        .bg(theme.surface)
        .font_family(fonts::FAMILY_MONO)
        .text_type(ladder.code)
        .child(text.to_owned())
}
