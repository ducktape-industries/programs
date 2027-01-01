//! Everything one press would answer, written out whole above its Approve and Decline: the unlike
//! requests first, then each group of alike ones with what tells them apart; the same list as it
//! is sent, and how each stood after.
use std::collections::HashMap;

use approvals_contract::headline;
use view::accounts::Names;
use view::design::{Ladder, Nav, Page, Step, space, step};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::alike::Group;
use crate::batch::{Batch, Each, Stood};
use crate::describe::{Asks, Said};
use crate::lists::Lists;
use crate::read::Asked;
use crate::send::{Stands, Verb};
use crate::ui::Within;
use crate::{Requests, Screen, ui, words};

type Marks<'a> = &'a dyn Fn(usize, &Asked) -> AnyElement;
type Askers<'a> = &'a dyn Fn(&Asked) -> Div;
type Refusals<'a> = &'a dyn Fn(&Asked) -> Option<AnyElement>;
type Steps = HashMap<u64, design::Moved<Option<Step>>>;

/// What stands around each request that is written out: its mark, who asked, and why an answer to it
/// did not land or whom it waits for.
#[derive(Clone, Copy)]
struct Around<'a> {
    marks: Marks<'a>,
    askers: Askers<'a>,
    refusals: Refusals<'a>,
}

pub(crate) fn chosen(
    view: &Requests,
    nav: Nav,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let answering = &view.answering;
    let count = answering.ticked();
    let clear = cx.listener(|view: &mut Requests, _: &ClickEvent, window, cx| {
        view.clear(window, cx);
    });
    let clear = design::button("approval-clear", say!(clear), ladder, theme, clear)
        .kind(design::Kind::Quiet);
    let page =
        design::page("approval-page", words::selected(count), nav, ladder, theme).trailing(clear);
    let lists = view.listed();
    let Some(waiting) = lists.as_deref().and_then(Lists::waits) else {
        return page;
    };
    let ticked = |group: &&Group| {
        let mut members = group.members.iter();
        members.any(|at| answering.is_ticked(waiting.asked[*at].n))
    };
    let mut groups: Vec<&Group> = waiting.groups.iter().filter(ticked).collect();
    groups.sort_by_key(|group| !group.is_alone());
    let enabled = !answering.is_sending();
    let askers = |asked: &Asked| ui::by_with_its_origin(view, asked, ladder, theme, cx);
    let tick = |at: usize, asked: &Asked| {
        let n = asked.n;
        let group = groups.iter().find(|group| group.members.contains(&at));
        let varies = group.and_then(|group| group.varies);
        let what = varies.map(|varies| value_of(view.names(), &asked.asks, varies));
        let toggle =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.tick(&[n], cx));
        let label = words::tick(1, what.as_deref().unwrap_or(headline(&asked.why)));
        let on = answering.is_ticked(n);
        let id = format!("approval-chosen-{n}");
        design::tick_box(id, label, on, enabled, ladder, theme, toggle).into_any_element()
    };
    let refusals = |asked: &Asked| {
        let id = format!("approval-refusal-{}", asked.n);
        let stopped = ui::stopped(view, id, asked, ladder, theme)?;
        Some(stopped.into_any_element())
    };
    let verbs = [
        (Verb::Approve, "approval-approve-all", design::Kind::Primary),
        (Verb::Decline, "approval-decline-all", design::Kind::Outline),
    ];
    let elsewhere = ui::approves_elsewhere(view, ladder, theme);
    let verbs = verbs.into_iter();
    let verbs = verbs.filter(|(verb, ..)| elsewhere.is_none() || *verb != Verb::Approve);
    let verbs = verbs.map(|(verb, id, kind)| {
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| {
            view.answer_ticked(verb, cx)
        });
        design::button(id, words::verb_of(verb, count), ladder, theme, press)
            .kind(kind)
            .enabled(enabled)
            .into_any_element()
    });
    let listed = written_out(
        Within { view, cx },
        &waiting.asked,
        &groups,
        Around {
            marks: &tick,
            askers: &askers,
            refusals: &refusals,
        },
        ladder,
        theme,
    );
    let verbs = ui::verb_row(verbs.collect(), ladder);
    let verbs = ui::under(elsewhere, verbs);
    page.child(laid(listed, verbs, ladder, theme))
}

pub(crate) fn batch(
    view: &Requests,
    batch: &Batch,
    nav: Nav,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let page = design::page("approval-page", batch.title(), nav, ladder, theme);
    let steps = batch.each.iter().map(|each| (each.asked.n, step_of(each)));
    let steps = &batch.steps.of(steps, cx);
    let whole = batch.is_first_pass() || batch.all_landed();
    let listed = match whole {
        true => {
            let asked: Vec<Asked> = batch.each.iter().map(|each| each.asked.clone()).collect();
            let askers = |asked: &Asked| ui::by_with_its_origin(view, asked, ladder, theme, cx);
            let groups: Vec<&Group> = batch.groups.iter().collect();
            let marked = |at: usize, _: &Asked| {
                let mark = mark(&batch.each[at], steps, ladder, theme);
                where_its_tick_stood(mark, ladder)
            };
            let waits = |asked: &Asked| {
                let each = batch.each.iter().find(|each| each.asked.n == asked.n)?;
                let waits = design::capital(&each.waits_for(view.names())?);
                let id = format!("approval-passed-to-{}", asked.n);
                let waits = ui::quiet(id, waits, ladder, theme);
                let waits = view.once_named(div().child(waits), each.names());
                Some(waits.into_any_element())
            };
            written_out(
                Within { view, cx },
                &asked,
                &groups,
                Around {
                    marks: &marked,
                    askers: &askers,
                    refusals: &waits,
                },
                ladder,
                theme,
            )
        }
        false => stood_after(view, batch, steps, ladder, theme, cx),
    };
    let foot = match batch.is_out() {
        true => {
            let (landed, of, verb) = batch.progress();
            let said = words::progress(landed, of, verb);
            let share = landed as f32 / of.max(1) as f32;
            div()
                .flex()
                .flex_col()
                .gap(space::SM)
                .child(
                    div()
                        .id("approval-progress-said")
                        .text_type(ladder.secondary)
                        .font_weight(FontWeight::MEDIUM)
                        .child(said.clone()),
                )
                .child(design::bar(
                    "approval-progress",
                    said,
                    share,
                    theme.foreground,
                    theme,
                ))
        }
        false => {
            let done = cx.listener(|view: &mut Requests, _: &ClickEvent, window, cx| {
                view.done(window, cx);
            });
            let done = design::button("approval-done", say!(done), ladder, theme, done)
                .kind(design::Kind::Primary);
            ui::verb_row(vec![done.into_any_element()], ladder)
        }
    };
    page.child(laid(listed, foot, ladder, theme))
}

pub(crate) fn answered(
    view: &Requests,
    opened: u64,
    nav: Nav,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let names = view.names();
    let lists = view.listed();
    let found = lists.as_ref().and_then(|lists| {
        let given = lists.given();
        let holds = |group: &&Group| {
            let mut members = group.members.iter();
            members.any(|at| given[*at].asked.n == opened)
        };
        let group = lists.groups().iter().find(holds)?;
        Some((given, group))
    });
    let Some((given, group)) = found else {
        return design::page("approval-page", say!(request), nav, ladder, theme);
    };
    let (title, _) = words::answers(&given[group.first()].answered, group.members.len());
    let asked: Vec<Asked> = given.iter().map(|given| given.asked.clone()).collect();
    let askers = |asked: &Asked| ui::by_with_its_origin(view, asked, ladder, theme, cx);
    let varies = group.varies.unwrap_or_default();
    let opens = |_: usize, asked: &Asked| {
        let n = asked.n;
        let open = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| {
            view.go(Screen::Picked(n), cx)
        });
        design::icon_button(
            format!("approval-open-{n}"),
            design::icon("arrow-right", ladder.icon_row).text_color(theme.muted),
            words::open(&value_of(names, &asked.asks, varies)),
            ladder,
            theme,
            open,
        )
        .into_any_element()
    };
    let listed = div().p(space::BLOCK).child(alike(
        Within { view, cx },
        &asked,
        group,
        Around {
            marks: &opens,
            askers: &askers,
            refusals: &|_| None,
        },
        ladder,
        theme,
    ));
    let page = design::page("approval-page", title, nav, ladder, theme);
    page.child(
        ui::body("approval-answered")
            .child(listed)
            .children(ui::scroll_end(ladder)),
    )
}

fn laid(listed: Div, foot: Div, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let foot = div()
        .p(space::BLOCK)
        .border_t_1()
        .border_color(theme.border)
        .child(foot);
    ui::body("approval-gathered")
        .child(listed.p(space::BLOCK))
        .child(foot)
        .children(ui::scroll_end(ladder))
}

fn written_out(
    within: Within<'_>,
    asked: &[Asked],
    groups: &[&Group],
    around: Around<'_>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let (alone, alike_ones): (Vec<&Group>, Vec<&Group>) =
        groups.iter().partition(|group| group.is_alone());
    let head = match alike_ones.is_empty() {
        true => say!(requests),
        false => say!(unlike_others),
    };
    let head = (!alone.is_empty()).then(|| ui::head("approval-unlike", head, ladder, theme));
    let alone = alone
        .iter()
        .map(|group| single(within, asked, group.first(), around, ladder, theme));
    let alike_ones = alike_ones
        .iter()
        .map(|group| alike(within, asked, group, around, ladder, theme));
    div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(ui::quiet(
            "approval-each",
            say!(each_request_is_signed_on),
            ladder,
            theme,
        ))
        .children(head)
        .children(alone)
        .children(alike_ones)
}

fn single(
    within: Within<'_>,
    asked: &[Asked],
    at: usize,
    around: Around<'_>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let mark = (around.marks)(at, &asked[at]);
    let asked = &asked[at];
    div()
        .id(format!("approval-single-{}", asked.n))
        .role(Role::Group)
        .aria_label(headline(&asked.why).to_owned())
        .flex()
        .items_start()
        .gap(space::MD)
        .map(|single| design::wraps(single, ladder))
        .pb(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(mark)
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(ui::each_line(&asked.why))
                .children(whole(within, asked, ladder, theme))
                .child((around.askers)(asked))
                .children((around.refusals)(asked)),
        )
        .into_any_element()
}

fn whole(within: Within<'_>, asked: &Asked, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let n = asked.n;
    match &*asked.asks {
        Asks::Decision(_) => Vec::new(),
        Asks::One(said) => {
            let place = n.to_string();
            vec![ui::one_op(within, &place, said, None, ladder, theme)]
        }
        Asks::Several { ops, .. } => {
            let together = ui::quiet(
                "approval-together",
                words::together(ops.len()),
                ladder,
                theme,
            );
            let each = ops.iter().enumerate().map(|(at, said)| {
                let place = format!("{n}-{at}");
                div()
                    .id(format!("approval-op-{at}"))
                    .child(ui::one_op(within, &place, said, None, ladder, theme))
                    .into_any_element()
            });
            std::iter::once(together).chain(each).collect()
        }
    }
}

fn alike(
    within: Within<'_>,
    asked: &[Asked],
    group: &Group,
    around: Around<'_>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let first = &asked[group.first()];
    let varies = group.varies.unwrap_or_default();
    let values = group.members.iter().map(|at| {
        let one = &asked[*at];
        let value = div()
            .id(format!("approval-alike-value-{}", one.n))
            .flex()
            .items_center()
            .gap(space::SM)
            .text_type(ladder.secondary)
            .child((around.marks)(*at, one))
            .children(told_apart(within, one, varies, ladder, theme));
        div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(value)
            .children((around.refusals)(one))
            .into_any_element()
    });
    div()
        .id(format!("approval-gathered-{}", first.n))
        .role(Role::Group)
        .aria_label(headline(&group.why).to_owned())
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(ui::head(
            "approval-alike-count",
            words::alike(group.members.len()),
            ladder,
            theme,
        ))
        .children(ui::each_line(&group.why))
        .children(act_of(within, first, group.varies, ladder, theme))
        .child((around.askers)(first))
        .child(ui::columns(values.collect(), ladder).pt(space::SM))
        .into_any_element()
}

fn act_of(
    within: Within<'_>,
    asked: &Asked,
    but: Option<usize>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let place = asked.n.to_string();
    match &*asked.asks {
        Asks::One(said) => Some(ui::one_op(within, &place, said, but, ladder, theme)),
        Asks::Decision(_) | Asks::Several { .. } => None,
    }
}

fn told_apart(
    within: Within<'_>,
    asked: &Asked,
    varies: usize,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let place = asked.n.to_string();
    match &*asked.asks {
        Asks::One(said) => Some(ui::varying(within, &place, said, varies, ladder, theme)),
        Asks::Decision(_) | Asks::Several { .. } => None,
    }
}

fn value_of(names: &Names, asks: &Asks, varies: usize) -> String {
    match asks {
        Asks::One(said) => ui::varying_words(names, said, varies),
        Asks::Decision(_) | Asks::Several { .. } => String::new(),
    }
}

fn where_its_tick_stood(mark: AnyElement, ladder: &Ladder) -> AnyElement {
    div()
        .flex_none()
        .min_w(ladder.hit)
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .justify_center()
        .child(mark)
        .into_any_element()
}

fn step_of(each: &Each) -> Option<Step> {
    match each.stood {
        Stood::Sending => Some(Step::Going),
        Stood::Next => Some(Step::Waits),
        Stood::Landed => match each.verb {
            Verb::Approve => Some(Step::Done),
            Verb::Decline => Some(Step::TurnedDown),
            Verb::PassOn => None,
        },
        Stood::Over(_) | Stood::Stopped => None,
    }
}

fn mark(each: &Each, steps: &Steps, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let n = each.asked.n;
    if let Some(now) = step_of(each) {
        let (id, word) = match now {
            Step::Going => ("sending", say!(sending)),
            Step::Waits => ("next", say!(waits_its_turn)),
            Step::Done => ("landed", say!(approved_in_text)),
            Step::TurnedDown => ("declined", say!(declined_in_text)),
        };
        let was = steps.get(&n).and_then(|moved| moved.from);
        return step(format!("approval-{id}-{n}"), word, now, was, ladder, theme)
            .into_any_element();
    }
    let (id, word, glyph, tone) = match each.stands() {
        Some(Stands::NeedsPress) => (
            "needs-press",
            say!(waiting_for_your_press),
            "circle",
            theme.muted,
        ),
        Some(Stands::Unrecorded) => (
            "unrecorded",
            say!(ran_not_recorded),
            "circle",
            theme.warning,
        ),
        Some(Stands::Unknown) => ("unknown", say!(not_known_yet), "circle", theme.warning),
        Some(Stands::Refused) => ("refused", say!(refused_in_text), "circle-x", theme.danger),
        Some(Stands::NeedsAnother) => (
            "needs-another",
            say!(needs_someone_else),
            "circle",
            theme.warning,
        ),
        None if each.stood == Stood::Landed => {
            ("passed-on", say!(passed_on), "arrow-right", theme.muted)
        }
        None => ("over", say!(over_already), "circle", theme.muted),
    };
    div()
        .id(format!("approval-{id}-{n}"))
        .flex_none()
        .role(Role::Image)
        .aria_label(word)
        .child(design::icon(glyph, ladder.icon_row).text_color(tone))
        .into_any_element()
}

const SECTIONS: [(Stands, &str, Words); 5] = [
    (
        Stands::NeedsAnother,
        "approval-needs-another",
        crate::sentences::needs_someone_elses_approval_and,
    ),
    (
        Stands::Refused,
        "approval-refused",
        crate::sentences::refused_and_still_waiting_for,
    ),
    (
        Stands::NeedsPress,
        "approval-needs-press",
        crate::sentences::app_asks_you_about_each,
    ),
    (
        Stands::Unrecorded,
        "approval-unrecorded",
        crate::sentences::ran_and_not_recorded_as,
    ),
    (
        Stands::Unknown,
        "approval-not-known",
        crate::sentences::sent_and_not_known_yet,
    ),
];

fn stood_after(
    view: &Requests,
    batch: &Batch,
    steps: &Steps,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Div {
    let mut laid = div().flex().flex_col().gap(space::MD);
    for (stands, id, head) in SECTIONS {
        let each = batch.each.iter().enumerate();
        let ours = each.filter(|(_, each)| each.stands() == Some(stands));
        let ours: Vec<AnyElement> = ours
            .map(|(at, each)| match stands {
                Stands::Unknown => landed_one(view, each, steps, ladder, theme),
                _ => stopped_one(view, at, each, steps, ladder, theme, cx),
            })
            .collect();
        if !ours.is_empty() {
            laid = laid.child(ui::head(id, head, ladder, theme));
        }
        laid = laid.children(ours);
    }
    let over = (batch.each.iter()).filter(|each| matches!(each.stood, Stood::Over(_)));
    let over: Vec<AnyElement> = over
        .map(|each| landed_one(view, each, steps, ladder, theme))
        .collect();
    if !over.is_empty() {
        laid = laid.child(ui::quiet(
            "approval-over",
            say!(over_before_your_answer_came),
            ladder,
            theme,
        ));
    }
    laid = laid.children(over);
    for (verb, id) in [
        (Verb::Approve, "approval-approved"),
        (Verb::Decline, "approval-declined"),
        (Verb::PassOn, "approval-passed-on"),
    ] {
        let landed = |(_, each): &(usize, &Each)| {
            let ours = each.verb == verb;
            ours && each.stood == Stood::Landed
        };
        let landed: Vec<(usize, &Each)> = batch.each.iter().enumerate().filter(landed).collect();
        if landed.is_empty() {
            continue;
        }
        let head = words::landed(verb, landed.len());
        laid = laid.child(ui::head(id, head, ladder, theme));
        let places: Vec<usize> = landed.iter().map(|(at, _)| *at).collect();
        for group in &batch.groups {
            let ours: Vec<usize> = (group.members.iter().copied())
                .filter(|at| places.contains(at))
                .collect();
            laid = laid.children(landed_group(
                view, batch, group, &ours, steps, ladder, theme,
            ));
        }
    }
    laid
}

fn landed_one(
    view: &Requests,
    each: &Each,
    steps: &Steps,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let names = view.names();
    let line = match &*each.asked.asks {
        Asks::One(Said::Described(told)) => words::line(names, told, None),
        Asks::Decision(_) | Asks::One(Said::Unread(_)) => headline(&each.asked.why).to_owned(),
        Asks::Several { ops, .. } => {
            let why = headline(&each.asked.why);
            format!("{} · {why}", words::operations(ops.len()))
        }
    };
    let line = match &each.stood {
        Stood::Over(over) => format!("{line} · {}", words::over(over, |by| ui::called(names, by))),
        Stood::Next | Stood::Sending | Stood::Landed | Stood::Stopped => {
            match each.waits_for(names) {
                Some(waits) => format!("{line} · {waits}"),
                None => line,
            }
        }
    };
    div()
        .flex()
        .items_center()
        .gap(space::MD)
        .text_type(ladder.secondary)
        .child(mark(each, steps, ladder, theme))
        .child(view.once_named(div().min_w_0().child(line), each.names()))
        .into_any_element()
}

fn landed_group(
    view: &Requests,
    batch: &Batch,
    group: &Group,
    ours: &[usize],
    steps: &Steps,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let names = view.names();
    let first = batch.each.get(*ours.first()?)?;
    let Some(varies) = group.varies else {
        return Some(landed_one(view, first, steps, ladder, theme));
    };
    let title = match &*first.asked.asks {
        Asks::One(said) => words::said_line(names, said, group.varies),
        Asks::Decision(_) | Asks::Several { .. } => String::new(),
    };
    let values = ours.iter().map(|at| {
        let each = &batch.each[*at];
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .text_type(ladder.secondary)
            .child(mark(each, steps, ladder, theme))
            .child(
                view.once_named(
                    div()
                        .min_w_0()
                        .child(value_of(names, &each.asked.asks, varies)),
                    each.names(),
                ),
            )
            .into_any_element()
    });
    let title = div().text_type(ladder.secondary).child(title);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(view.once_named(title, first.names()))
            .child(ui::columns(values.collect(), ladder))
            .into_any_element(),
    )
}

fn stopped_one(
    view: &Requests,
    at: usize,
    each: &Each,
    steps: &Steps,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let names = view.names();
    let asked = &each.asked;
    let n = asked.n;
    let stands = each.stands();
    let told = (each.stop.as_ref()).filter(|_| stands != Some(Stands::NeedsPress));
    let why = told.map(|stop| {
        let why = words::stopped(names, stop, &asked.asks);
        let why = ui::refusal(format!("approval-refusal-{n}"), why, ladder, theme);
        view.once_named(why, asked.asks.accounts())
    });
    let needs = each.stop.as_ref().map(|stop| stop.whom(names));
    let needs = needs.unwrap_or_default();
    let offered = match stands {
        Some(Stands::Unrecorded) => vec![Verb::Approve],
        Some(Stands::NeedsAnother) if needs.is_empty() => vec![Verb::Decline],
        Some(Stands::NeedsAnother) => vec![Verb::PassOn, Verb::Decline],
        _ => vec![Verb::Approve, Verb::Decline],
    };
    let verbs = offered.into_iter().map(|verb| {
        let word = match (verb == each.verb, verb) {
            (_, Verb::PassOn) => words::ask(&needs),
            (true, Verb::Approve) => words::approve_after(stands).to_owned(),
            (true, Verb::Decline) => say!(try_again).to_owned(),
            (false, verb) => words::answer(verb.label()),
        };
        let id = match verb {
            Verb::Approve => format!("approval-approve-{n}"),
            Verb::Decline => format!("approval-decline-{n}"),
            Verb::PassOn => format!("approval-pass-on-{n}"),
        };
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| {
            view.answer_again(at, verb, cx)
        });
        let button = design::button(id, word, ladder, theme, press)
            .kind(design::Kind::Outline)
            .enabled(!view.answering.is_sending());
        match (verb, &each.stop) {
            (Verb::PassOn, Some(stop)) => ui::asks_whom(view, stop, button),
            _ => button.into_any_element(),
        }
    });
    div()
        .id(format!("approval-refused-one-{n}"))
        .role(Role::Group)
        .aria_label(headline(&asked.why).to_owned())
        .flex()
        .items_start()
        .gap(space::MD)
        .map(|stopped| design::wraps(stopped, ladder))
        .pb(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(mark(each, steps, ladder, theme))
        .child(
            design::beside(div())
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(ui::each_line(&asked.why))
                .children(whole(Within { view, cx }, asked, ladder, theme))
                .children(why)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(space::SM)
                        .pt(space::XS)
                        .children(verbs),
                ),
        )
        .into_any_element()
}
