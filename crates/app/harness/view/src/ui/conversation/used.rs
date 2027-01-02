//! What a conversation is to whoever runs its agent, over its page: how it was opened and what its
//! agent notes of it, what waits in it, what fills its context and what each turn used. In a window
//! it is closed from here, and under a finger from the page's own sheet.
use harness_contract::{Body, ThreadRow};
use view::design::{Face, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Memo, Stateful};
use working_view::Doing;

use super::about::asker;
use super::{Look, payload_beside};
use crate::entries::{Waiting, waiting};
use crate::read::Transcript;
use crate::ui::{
    back, closed_badge, current_badge, failing_badge, meter, nobody_answers, opens_the_file, panel,
    state_badge, thread_to_come,
};
use crate::waits::under_way_words;
use crate::words::{
    closes, context_words, conversation_label, first_line, held_rest, is_uncounted, mentions,
    opened_words, problem_of, quoted, status, stays_open, usage_words, waiting_words,
};
use crate::{Agents, Arm, links};

const PAGE: &str = "conversation-used";
const METER: f32 = 160.;
const FACE: Face = Face::of(20.);

pub(crate) fn page(cx: &Context<Agents>, theme: &Theme, ladder: &design::Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(PAGE, move |view, _, cx| {
        let look = Look::of(view, cx, &theme, &ladder);
        let page = div()
            .id(PAGE)
            .flex_1()
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex();
        let Some(conversation) = view.conversation_read() else {
            return page;
        };
        let shown = view.transcript();
        let body = match (
            thread_to_come(view, conversation, cx, &theme, &ladder),
            &shown,
        ) {
            (Some(to_come), _) => look.inset(div()).py(space::LG).child(to_come),
            (None, Some(shown)) => used(view, shown, &look, cx),
            (None, None) => div(),
        };
        let back = (!ladder.touch).then(|| {
            let to = back("used-back", view.parent_name(), cx, &theme, &ladder);
            look.inset(div()).flex().child(to)
        });
        let used = div()
            .id("used-scroll")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .pb(space::BLOCK)
            .children(back)
            .child(body);
        page.child(used).children(payload_beside(view, &look, cx))
    })
}

fn small(words: impl Into<SharedString>, look: &Look) -> Div {
    div()
        .min_w_0()
        .text_type(look.sizes.small)
        .text_color(look.theme.muted)
        .child(words.into())
}

fn fact(id: &'static str, label: &str, value: impl IntoElement, look: &Look) -> Stateful<Div> {
    look.inset(div().id(id))
        .py(space::MD)
        .border_b_1()
        .border_color(look.theme.border)
        .child(small(label.to_owned(), look))
        .child(div().text_type(look.sizes.words).child(value))
}

fn measured(view: &Agents, row: &ThreadRow) -> Option<harness_contract::Context> {
    let kept = match row.context {
        harness_contract::Context::Measured(0) => {
            let talk = view.talk()?;
            let report = talk.context.report.ready()?.as_ref()?;
            report.measured
        }
        measured => return Some(measured),
    };
    (kept > 0).then_some(harness_contract::Context::Measured(kept))
}

fn used(view: &Agents, shown: &Transcript, look: &Look, cx: &mut Context<Agents>) -> Div {
    let Look { ladder, theme, .. } = look;
    let row = &shown.thread;
    let window = shown.reach().and_then(|reached| reached.window.tokens());
    let measured = measured(view, row);
    let words = match measured {
        Some(context) => context_words(context, window),
        None if view.is_context_told() => say!(not_measured_yet).to_owned(),
        None => crate::ui::work::NOT_TOLD_YET.to_owned(),
    };
    let meter =
        measured.and_then(|context| meter(context, window, shown.threshold(), METER, theme));
    let context = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(words)
        .children(meter);
    let summaries = say!(count_of_summaries, summaries = shown.tally.summaries);
    let fills = crate::ui::context::panel(cx, theme, ladder);
    let turns_head = say!(
        turns_in_last_turns_frames,
        turns = crate::turns::FRAMES_READ
    );
    let turns_head = look
        .inset(div().id("usage-turns"))
        .pt(space::LG)
        .pb(space::XS)
        .text_type(look.sizes.section)
        .font_weight(FontWeight::SEMIBOLD)
        .role(Role::Heading)
        .aria_level(2)
        .child(turns_head);
    div()
        .child(head(view, shown, look, cx))
        .children(closing(view, shown, look, cx))
        .children(warnings(view, shown, look))
        .child(stands(view, shown, look))
        .children(held(view, shown, look))
        .child(fact(
            "thread-context",
            say!(context_at_last_model_call),
            context,
            look,
        ))
        .child(fact(
            "thread-usage",
            say!(tokens),
            match is_uncounted(shown) {
                true => say!(tokens_not_recorded).to_owned(),
                false => usage_words(&shown.tally.usage),
            },
            look,
        ))
        .child(fact("thread-summaries", say!(summaries), summaries, look))
        .child(look.inset(div()).py(space::LG).child(fills))
        .child(turns_head)
        .children(turns(view, look))
}

fn head(view: &Agents, shown: &Transcript, look: &Look, cx: &mut Context<Agents>) -> Div {
    let Look { ladder, theme, .. } = look;
    let called = view.called();
    let row = &shown.thread;
    let setup = shown.setup.as_ref();
    let is_current = setup.is_some_and(|setup| setup.current == Some(row.id));
    let current = is_current.then(|| current_badge("thread-current", theme, ladder));
    let title = design::heading("thread-place", conversation_label(row, called), 1, theme)
        .text_type(look.sizes.title)
        .min_w_0()
        .max_w_full();
    let topic = shown.topic.as_ref().map(|topic| {
        div()
            .id("thread-topic")
            .text_type(look.sizes.words)
            .text_color(theme.muted)
            .child(quoted(topic))
    });
    let words = div()
        .min_w_0()
        .max_w_full()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(space::SM)
                .child(title)
                .children(current),
        )
        .children(topic)
        .child(small(opened_words(shown, called), look))
        .children(stays_open(shown, called).map(|words| small(words, look)));
    let acts = (!ladder.touch).then(|| acts(view, shown, look, cx));
    look.inset(div())
        .py(space::LG)
        .border_b_1()
        .border_color(theme.border)
        .flex()
        .flex_wrap()
        .items_start()
        .justify_between()
        .gap(space::LG)
        .child(words)
        .children(acts)
}

fn acts(view: &Agents, shown: &Transcript, look: &Look, cx: &mut Context<Agents>) -> Div {
    let Look { ladder, theme, .. } = look;
    let row = &shown.thread;
    let id = row.id;
    let opening = shown.opening.as_ref();
    let open = opening.and_then(|opening| opening.offered(&view.chain));
    let open = open.map(|(label, link)| {
        design::open_header_action("thread-open", "external-link", label, link, ladder, theme)
    });
    let link = links::work_link(&view.chain, row.agent, &row.place);
    let copy = link.map(|link| {
        let copied = link.clone();
        let copy = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.copy(copied.clone(), cx)
        });
        design::button("thread-copy", say!(copy_link), ladder, theme, copy)
            .result(say!(copied), view.answers.of(&link, cx))
            .kind(design::Kind::Quiet)
    });
    let may_close = view.me == Some(row.manager) && !row.closed;
    let close = may_close.then(|| {
        let arm = cx.listener(move |view: &mut Agents, _: &ClickEvent, window, cx| {
            view.arm(Arm::Close(id), window, cx)
        });
        design::button("thread-close", say!(close_ellipsis), ladder, theme, arm)
            .kind(design::Kind::Quiet)
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .children(open)
        .children(copy)
        .children(close)
}

fn closing(
    view: &Agents,
    shown: &Transcript,
    look: &Look,
    cx: &mut Context<Agents>,
) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let id = shown.thread.id;
    let is_asked = view.arming == Some(Arm::Close(id)) && !ladder.touch;
    if !is_asked {
        return None;
    }
    let confirm =
        cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.act(Arm::Close(id), cx));
    let cancel =
        cx.listener(|view: &mut Agents, _: &ClickEvent, window, cx| view.disarm(window, cx));
    let label = say!(close_conversation);
    let confirm = design::button("thread-close-confirm", label, ladder, theme, confirm)
        .kind(design::Kind::Primary)
        .busy(view.acting.is_some());
    let cancel = design::button("thread-close-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Outline);
    let asks = panel("thread-closing", theme.danger_soft, theme)
        .child(closes(shown, view.called()))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::SM)
                .child(cancel)
                .child(confirm),
        );
    Some(look.inset(div()).py(space::LG).child(asks))
}

fn warnings(view: &Agents, shown: &Transcript, look: &Look) -> Option<Div> {
    let theme = &look.theme;
    let setup = shown.setup.as_ref();
    let unserved = view.talk().and_then(|talk| talk.unserved());
    let unserved =
        unserved.map(|why| nobody_answers("thread-unserved", view, &why, theme, &look.ladder));
    let problem = setup.and_then(problem_of);
    let file = setup.and_then(|setup| opens_the_file(view, setup, theme, &look.ladder));
    let problem = problem.map(|problem| {
        panel("thread-problem", theme.danger_soft, theme)
            .child(div().font_weight(FontWeight::MEDIUM).child(problem))
            .children(file.map(|file| div().flex().pt(space::XS).child(file)))
    });
    let is_warned = unserved.is_some() || problem.is_some();
    is_warned.then(|| {
        look.inset(div())
            .py(space::LG)
            .flex()
            .flex_col()
            .gap(space::MD)
            .children(unserved)
            .children(problem)
    })
}

fn stands(view: &Agents, shown: &Transcript, look: &Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let row = &shown.thread;
    let record = view.record();
    let does = record.is_at_work(row.id).then(|| record.doing(row.id));
    let is_unserved = view.talk().is_some_and(|talk| talk.unserved().is_some());
    let turns = view
        .talk()
        .and_then(|talk| talk.turns.newest.ready().map(|newest| newest.since_message));
    let status = status(shown, is_unserved, does.as_ref(), turns.unwrap_or_default());
    let badge = match status.state {
        Some(state) => state_badge("thread-state", state, theme, ladder),
        None => closed_badge("thread-state", theme, ladder),
    };
    let failing = failing_badge(
        "thread-failing",
        shown.failing.as_ref(),
        row.closed,
        theme,
        ladder,
    );
    let is_taken = does != Some(Doing::Unanswered);
    let wait = waiting_words(shown).map(|words| {
        small(words, look)
            .id("thread-wait")
            .when(!is_taken, |words| words.text_color(theme.warning))
    });
    let under_way = under_way_words(shown, view.called(), &view.waits());
    let under_way = under_way.map(|words| small(words, look).id("thread-under-way"));
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(badge)
        .children(failing)
        .child(div().id("thread-asking").min_w_0().child(status.words))
        .child(small(status.caption, look));
    let stands = div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(line)
        .children(wait)
        .children(under_way);
    fact("thread-strip", say!(now), stands, look)
}

fn held(view: &Agents, shown: &Transcript, look: &Look) -> Option<Stateful<Div>> {
    if shown.held.is_empty() {
        return None;
    }
    let called = view.called();
    let lines = shown.held.iter().flat_map(waiting).enumerate();
    let lines = lines.map(|(index, Waiting { by, name, text })| {
        let (wearer, name) = asker(view, by, name.as_ref());
        let words = div()
            .min_w_0()
            .flex()
            .flex_col()
            .child(div().font_weight(FontWeight::MEDIUM).child(name))
            .child(first_line(&mentions(&text, called)));
        div()
            .id(SharedString::from(format!("held-{index}")))
            .flex()
            .gap(space::MD)
            .child(design::face(wearer, FACE, &look.theme))
            .child(words)
    });
    let lines = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(lines)
        .children(held_rest(shown).map(|rest| small(rest, look)));
    let label = say!(waiting_they_follow_when_turn);
    Some(fact("thread-held", label, lines, look))
}

fn turns(view: &Agents, look: &Look) -> Vec<Stateful<Div>> {
    let Some(talk) = view.talk() else {
        return Vec::new();
    };
    let newest = talk
        .turns
        .newest
        .ready()
        .into_iter()
        .flat_map(|newest| &newest.turns);
    let turns = newest.filter_map(|frame| match &frame.body {
        Body::Turn { usage, .. } => Some((frame, usage)),
        _ => None,
    });
    let rows = turns.map(|(frame, usage)| {
        look.inset(div().id(SharedString::from(format!("turn-{}", frame.seq))))
            .py(space::SM)
            .border_b_1()
            .border_color(look.theme.border)
            .flex()
            .flex_wrap()
            .items_baseline()
            .gap(space::MD)
            .child(
                div()
                    .flex_none()
                    .min_w(rem(110.))
                    .text_type(look.sizes.words)
                    .child(format!("#{} · {}", frame.seq, design::clock(frame.time))),
            )
            .child(small(
                match usage.is_counted() {
                    true => usage_words(usage),
                    false => say!(tokens_not_recorded).to_owned(),
                },
                look,
            ))
    });
    rows.collect()
}
