//! A request for lines: Decline before the first and after the last, Allow only after the last and only for the
//! text shown here. Neither the lines nor what they say are markup, links or controls.
use log_preview::{Line, Seen};
use view::Div;
use view::design::{Kind, Ladder};
use view::prelude::*;

use super::computers::{button, head, moves, network, refusal, unread, verbs};
use super::logs;
use crate::computers::Switch;
use crate::preview::Lines;
use crate::{Nodes, words};

pub(super) fn render(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let page = design::section(theme).flex_none().min_w_0();
    let still_reading = view.owned().is_none() && view.reader.account.is_some();
    if still_reading {
        return unread(view, ladder, theme, cx);
    }
    let Some((review, read)) = view.review.as_ref().zip(view.owned()) else {
        return page
            .child(design::quiet(say!(log_request_over), theme))
            .into_any_element();
    };
    let key = &review.node;
    let number = review.ask.ask;
    let agent = view.account_name(review.ask.by);
    let program = &review.ask.program;
    let name = read.name(key);
    let app = match read.computers.of(key) {
        Some(computer) => logs::title(computer, program),
        None => design::program_name(program).to_owned(),
    };
    let proof = review.proof();
    let title = match proof {
        Some(proof) => words::asks_for_lines(&agent, proof.lines),
        None => say!(asks_for_log, agent, name, app),
    };
    let page = page.child(head("nodes-log-head", title, ladder));
    let page = match review.allowed {
        Some(yes) => {
            let words = if yes {
                say!(log_allowed)
            } else {
                say!(log_declined)
            };
            page.child(design::announced(
                design::quiet(words, theme).id("nodes-log-answer"),
            ))
        }
        None if proof.is_some() => {
            page.child(design::quiet(say!(only_you_see_the_log, app, name), theme))
        }
        _ => page,
    };
    let busy = view.owned.is_busy();
    let decline = |id, cx: &mut Context<Nodes>| {
        let no = moves(None, cx, move |view, cx| view.answer_log(number, None, cx));
        button(id, say!(decline_log), Kind::Outline, no, ladder, theme)
            .enabled(!busy)
            .into_any_element()
    };
    let page = match review.allowed {
        Some(_) => page,
        None => page.child(verbs([decline("nodes-log-no", cx)])),
    };
    let page = match &review.lines {
        Lines::Shown(seen) => {
            let page = page.child(lines(seen, ladder, theme));
            if review.allowed.is_some() {
                return page.into_any_element();
            }
            let proof = seen.proof().clone();
            let explains = words::if_allowed(&agent, proof.lines, &network(view));
            let label = say!(allow_log, count = proof.lines);
            let yes = moves(None, cx, move |view, cx| {
                view.answer_log(number, Some(proof.clone()), cx)
            });
            let allow =
                button("nodes-log-yes", label, Kind::Primary, yes, ladder, theme).enabled(!busy);
            let controls = verbs([allow.into_any_element(), decline("nodes-log-no-below", cx)]);
            page.child(design::quiet(explains, theme)).child(controls)
        }
        _ if review.allowed.is_some() => page,
        Lines::Reading { .. } => page.child(design::quiet(say!(reading_the_log), theme)),
        Lines::OlderApp => page.child(design::quiet(say!(update_to_see_log), theme)),
        Lines::Empty | Lines::Unavailable => {
            let why = match &review.lines {
                Lines::Empty => say!(no_lines_here).to_owned(),
                _ => say!(log_unavailable, name),
            };
            let again = moves(None, cx, Nodes::show_again);
            let again = button(
                "nodes-log-again",
                say!(show_log_again),
                Kind::Outline,
                again,
                ladder,
                theme,
            );
            page.child(design::quiet(why, theme))
                .child(verbs([again.enabled(!busy).into_any_element()]))
        }
    };
    let why = refusal(view, key, Some(&Switch::LogAsk(number)), ladder, theme);
    page.children(why).into_any_element()
}

fn lines(seen: &Seen, ladder: &Ladder, theme: &Theme) -> Div {
    let mut last = None;
    let rows = seen.lines().iter().map(|line| {
        let day = design::day(line.millis);
        let begins = last.as_ref() != Some(&day);
        let date = begins.then(|| design::quiet(day.clone(), theme).pb(design::space::SM));
        last = Some(day);
        let header = design::quiet(header(line), theme);
        let text = div()
            .min_w_0()
            .font_family(design::fonts::FAMILY_MONO)
            .child(line.text.clone());
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_none()
            .children(date)
            .child(header)
            .child(text)
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .min_w_0()
        .bg(theme.surface_raised)
        .gap(design::space::SM)
        .p(design::space::MD)
        .text_type(ladder.secondary)
        .children(rows)
}

fn header(line: &Line) -> String {
    let seconds = design::local(line.millis) / 1000 % 86_400;
    let clock = format!(
        "{:02}:{:02}:{:02}.{:06}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        line.micros
    );
    let run = match line.run {
        None => "-".to_owned(),
        Some(run) => say!(log_run, run = run.to_string()),
    };
    format!("{} · {clock} · {run} · {}", line.number, line.by)
}
