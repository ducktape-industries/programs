//! The screen: the lists with the request a row or a link opened beside them, or one at a time
//! where both do not fit, and the card of one request.
use approvals_contract::headline;
use view::accounts::{Names, Principal};
use view::design::{Ladder, LinkCard, Nav, Page, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::alike::Group;
use crate::card::{COPY, Card};
use crate::describe::{Asks, Said};
use crate::read::{Asked, Reply, Shown};
use crate::send::Stands;
use crate::{Requests, Screen, gather, lists, signature, words};

const LIST: f32 = 400.;
const PANE_KEEPS: f32 = 440.;

pub(crate) const VOTE: &str = "approval-op-vote";

pub(crate) fn screen(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let docked = cx.measure(|size| design::docks(size.width.into(), LIST, PANE_KEEPS));
    if !docked {
        return match view.screen {
            Screen::Lists => lists::page(view, false, ladder, theme, cx).into_any_element(),
            _ => pane(view, false, ladder, theme, cx).into_any_element(),
        };
    }
    let list = div()
        .id("approval-list")
        .w(px(LIST))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme.border)
        .child(lists::page(view, true, ladder, theme, cx));
    let pane = div()
        .id("approval-pane")
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(pane(view, true, ladder, theme, cx));
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .child(list)
        .child(pane)
        .into_any_element()
}

fn pane(
    view: &Requests,
    docked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    match view.screen {
        Screen::Picked(_) | Screen::Linked(_) => {
            let nav = match (docked, view.answering.gathers()) {
                (true, false) => Nav::Child,
                _ => back(view, docked, cx),
            };
            request_page(view, nav, ladder, theme, cx)
        }
        Screen::Answered(n) => {
            let nav = match docked {
                true => Nav::Child,
                false => back(view, docked, cx),
            };
            gather::answered(view, n, nav, ladder, theme, cx)
        }
        Screen::Lists | Screen::Gathered => {
            let nav = match docked {
                true => Nav::Child,
                false => back(view, docked, cx),
            };
            match view.answering.batch() {
                Some(batch) => gather::batch(view, batch, nav, ladder, theme, cx),
                None if view.answering.gathers() => gather::chosen(view, nav, ladder, theme, cx),
                None => nothing_picked(view, nav, ladder, theme),
            }
        }
    }
}

fn request_page(
    view: &Requests,
    nav: Nav,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let request = body("approval-picked")
        .p(space::BLOCK)
        .child(showing(view, ladder, theme, cx));
    design::page("approval-page", words::REQUEST, nav, ladder, theme).child(request)
}

fn back(view: &Requests, docked: bool, cx: &Context<Requests>) -> Nav {
    let step = cx.listener(|view: &mut Requests, _: &ClickEvent, window, cx| {
        view.step_back(window, cx);
    });
    let hides_the_lists = !docked && view.visits.landed_on(1);
    if !hides_the_lists {
        return Nav::back(1, step);
    }
    let show = cx.listener(|view: &mut Requests, _: &ClickEvent, window, cx| {
        view.show_lists(cx);
        view.gives_the_list_the_keys(window);
    });
    Nav::landed(1, step, Requests::NAME, show)
}

fn nothing_picked(view: &Requests, nav: Nav, ladder: &Ladder, theme: &Theme) -> Page {
    let page = design::page("approval-page", words::REQUEST, nav, ladder, theme);
    let lists = view.listed();
    let waits = lists.is_some_and(|lists| !lists.numbers().is_empty());
    page.when(waits, |page| {
        page.child(design::empty_state(
            "approval-none-picked",
            "circle-check",
            words::PICK,
            words::PICK_HINT,
            ladder,
            theme,
        ))
    })
}

pub(crate) fn body(id: &'static str) -> Stateful<Div> {
    div().id(id).flex_1().min_h_0().overflow_y_scroll()
}

pub(crate) fn showing(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let Some(card) = view.card.as_ref().map(Entity::get) else {
        return design::waiting("approvals-reading", words::READING, theme).into_any_element();
    };
    match &*card.read {
        Loadable::Idle | Loadable::Loading(_) => {
            design::waiting("approvals-reading", words::READING, theme).into_any_element()
        }
        Loadable::Failed(refusal) => {
            let retry =
                cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.read_again(cx));
            design::refused("approval", design::sentence(refusal), ladder, theme, retry)
                .into_any_element()
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
            "no-such-approval",
            "circle-check",
            words::GONE,
            words::GONE_HINT,
            ladder,
            theme,
        )
        .into_any_element(),
        Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => match view.titled {
            true => under_its_title(view, &card, shown, ladder, theme, cx),
            false => alone(view, &card, shown, ladder, theme, cx),
        },
    }
}

fn under_its_title(
    view: &Requests,
    card: &Card,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let names = view.names();
    let wearer = view.accounts.faces().of(shown.asked.asker);
    let asks = &*shown.asked.asks;
    let whole = asks.is_told_whole_in_a_card(names);
    let signed = shown.signed(view.reader).filter(|_| whole);
    let answered = answered_beside(names, shown, |reply| {
        Some(reply.by) != view.reader && Some(reply) != signed
    });
    let (told, verbs) = match asks {
        Asks::One(said) if whole => (
            one_op(names, said, None, ladder, theme),
            answer(view, card, shown, ladder, theme, cx),
        ),
        _ => (
            summed(names, asks, ladder, theme),
            Some(review(asks, ladder, theme, cx).into_any_element()),
        ),
    };
    div()
        .id("approval")
        .role(Role::Group)
        .aria_label(headline(&shown.asked.why).to_owned())
        .w_full()
        .flex()
        .flex_col()
        .gap(space::MD)
        .px(space::XS)
        .pb(space::MD)
        .children(under_the_headline(&shown.asked.why))
        .child(by(wearer, &answered, ladder, theme))
        .children(origin(view, card, shown, ladder, theme, cx))
        .child(boxed("approval-op", theme).child(told))
        .children(stopped(view, shown, ladder, theme))
        .children(verbs)
        .into_any_element()
}

fn summed(names: &Names, asks: &Asks, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let line = |said: String| design::one_line(div().min_w_0(), ladder).child(said);
    let (together, lines) = match asks {
        Asks::One(said) => (None, vec![line(words::said_line(names, said, None))]),
        Asks::Several { ops, groups } => {
            let each = groups.iter().map(|group| {
                let first = &ops[group.first()];
                line(words::summed(
                    names,
                    group.members.len(),
                    first,
                    group.varies,
                ))
            });
            (Some(together(ops.len(), ladder)), each.collect())
        }
    };
    div()
        .id("approval-summed")
        .flex()
        .flex_col()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.foreground)
        .children(together)
        .children(lines)
        .into_any_element()
}

fn review(asks: &Asks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Requests>) -> Div {
    let press = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.open_whole(cx));
    let label = words::review_whole(asks);
    let button = design::button("approval-review", label, ladder, theme, press)
        .kind(design::Kind::Primary)
        .into_any_element();
    verb_row(vec![button], ladder)
}

fn together(count: usize, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("approval-together")
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .font_weight(FontWeight::MEDIUM)
        .child(design::icon("link", ladder.icon_row))
        .child(div().min_w_0().child(words::together(count)))
}

fn alone(
    view: &Requests,
    card: &Card,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let names = view.names();
    let why = div()
        .id("approval-why")
        .role(Role::Heading)
        .aria_level(2)
        .flex_1()
        .min_w_0()
        .font_weight(FontWeight::MEDIUM)
        .child(headline(&shown.asked.why).to_owned());
    let badge = (shown.status.as_ref()).map(|status| {
        design::status(
            "approval-badge",
            status.word.clone(),
            tone(status.tone),
            theme,
        )
        .text_type(ladder.caption)
    });
    let wearer = view.accounts.faces().of(shown.asked.asker);
    let standing = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::MD)
        .gap_y(space::XS)
        .children(badge)
        .child(by(
            wearer,
            &standing(names, shown, view.reader),
            ladder,
            theme,
        ));
    let told = div()
        .flex()
        .items_start()
        .gap(space::MD)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::SM)
                .child(why)
                .children(under_the_headline(&shown.asked.why))
                .child(standing),
        )
        .child(copy_link(card, ladder, theme, cx));
    let head = div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .p(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(told)
        .children(origin(view, card, shown, ladder, theme, cx));
    let asks = match &*shown.asked.asks {
        Asks::One(said) => boxed("approval-op", theme)
            .child(one_op(names, said, None, ladder, theme))
            .into_any_element(),
        Asks::Several { ops, groups } => several(names, ops, groups, ladder, theme),
    };
    div()
        .id("approval")
        .role(Role::Group)
        .aria_label(headline(&shown.asked.why).to_owned())
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .child(head)
        .child(div().p(space::BLOCK).child(asks))
        .children(
            stopped(view, shown, ladder, theme).map(|said| said.px(space::BLOCK).pb(space::BLOCK)),
        )
        .children(
            answer(view, card, shown, ladder, theme, cx)
                .map(|answer| div().px(space::BLOCK).pb(space::BLOCK).child(answer)),
        )
        .into_any_element()
}

pub(crate) fn each_line(why: &str) -> impl Iterator<Item = Div> {
    approvals_contract::lines(why).map(|line| div().child(line.to_owned()))
}

fn under_the_headline(why: &str) -> Option<Stateful<Div>> {
    let lines: Vec<Div> = each_line(why).skip(1).collect();
    let told = div().id("approval-told").flex().flex_col().gap(space::SM);
    (!lines.is_empty()).then(|| told.children(lines))
}

fn origin(
    view: &Requests,
    card: &Card,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Option<Div> {
    let link = shown.asked.from.as_deref()?;
    let toggle = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.toggle_origin(cx));
    let drawn = LinkCard {
        link,
        label: Some(origin_said(view, link)),
        caption: Some(words::CAME_FROM),
        standing: None,
        unfolded: card.unfolds_origin,
        whole: false,
        arriving: false,
        slim: false,
        frame_h,
    };
    let open = open_origin(link, cx);
    let drawn = design::link_card("approval-origin", drawn, ladder, theme, toggle, open);
    Some(div().bg(theme.background).child(drawn))
}

fn origin_said<'a>(view: &'a Requests, link: &'a str) -> &'a str {
    view.origins.label(link).unwrap_or(link)
}

fn open_origin(
    link: &str,
    cx: &Context<Requests>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let link = link.to_owned();
    cx.listener(move |_: &mut Requests, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link))
}

fn frame_h(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

fn copy_link(
    card: &Card,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> impl IntoElement + use<> {
    let copy = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.copy_link(cx));
    let answer = card.answers.of(COPY, cx);
    design::icon_button(
        COPY,
        design::done_icon("link", words::COPIED, answer, ladder.icon, theme),
        words::COPY_LINK,
        ladder,
        theme,
        copy,
    )
}

fn standing(names: &Names, shown: &Shown, reader: Option<u64>) -> String {
    let signed = shown.signed(reader);
    let answers = answered_beside(names, shown, |reply| Some(reply) != signed);
    let waits = shown.waits().then(|| words::WAITS_FOR_YOU.to_owned());
    let waits = waits.map(|said| format!(" · {said}")).unwrap_or_default();
    format!("{answers}{waits}")
}

fn answered_beside(names: &Names, shown: &Shown, told: impl Fn(&Reply) -> bool) -> String {
    let answers = shown.answers.iter().filter(|reply| told(reply));
    let said = answers.map(|reply| words::answered_by(&reply.answered, &called(names, reply.by)));
    said.map(|said| format!(" · {said}")).collect()
}

fn answer(
    view: &Requests,
    card: &Card,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Option<AnyElement> {
    let names = view.names();
    let verbs = verbs(view, shown, ladder, theme, cx);
    let signed = shown.signed(view.reader);
    let moved = card.signed.row((), signed.is_some(), cx);
    let is_new = moved.is_some_and(|moved| !moved.from);
    let held = match (verbs, signed) {
        (Some(verbs), _) => verbs.into_any_element(),
        (None, Some(signed)) => {
            let told = match is_new {
                true => design::clock,
                false => design::day,
            };
            let when = (signed.at.map(told)).unwrap_or_else(|| words::block(signed.height));
            let signer = called(names, signed.by);
            let signed = signature::Signed {
                name: &signer,
                said: words::answered_by(&signed.answered, &signer),
                caption: format!("{signer} · {when}"),
                is_new,
            };
            signature::signature(signed, ladder, theme).into_any_element()
        }
        (None, None) => return None,
    };
    let place = div()
        .id("approval-answer")
        .min_h(signature::height(ladder))
        .child(held);
    Some(place.into_any_element())
}

fn tone(tone: approvals_contract::Tone) -> design::Tone {
    match tone {
        approvals_contract::Tone::Quiet => design::Tone::Quiet,
        approvals_contract::Tone::Good => design::Tone::Good,
        approvals_contract::Tone::Warning => design::Tone::Warning,
        approvals_contract::Tone::Danger => design::Tone::Danger,
    }
}

pub(crate) fn called(names: &Names, account: u64) -> String {
    names.member(&Principal::Account(account))
}

pub(crate) fn by(wearer: Wearer, rest: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let asked = format!("{}{rest}", words::asked_by(&wearer.name));
    beside_its_face(wearer, ladder, theme).child(div().min_w_0().child(asked))
}

pub(crate) fn by_in_a_row(
    wearer: Wearer,
    from: Option<&str>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let from = from.map(|from| format!(" · {from}")).unwrap_or_default();
    let asked = format!("{}{from}", words::asked_by(&wearer.name));
    let asked = design::one_line(div().flex_1().min_w_0(), ladder).child(asked);
    beside_its_face(wearer, ladder, theme).child(asked)
}

pub(crate) fn by_with_its_origin(
    view: &Requests,
    asked: &Asked,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> Div {
    let wearer = view.accounts.faces().of(asked.asker);
    let Some(link) = &asked.from else {
        return by(wearer, "", ladder, theme);
    };
    let origin = origin_said(view, link);
    let said = format!("{} ·", words::asked_by(&wearer.name));
    let hovered = theme.foreground;
    let from = div()
        .id(format!("approval-from-{}", asked.n))
        .min_w_0()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |style| style.text_color(hovered).text_decoration_1())
        .child(design::one_line(div().min_w_0(), ladder).child(origin.to_owned()));
    let from = design::pressed(from, ladder)
        .role(Role::Link)
        .aria_label(words::open_origin(origin))
        .focusable()
        .on_click(open_origin(link, cx));
    let said = div().when(!ladder.narrow, Styled::flex_none).child(said);
    design::wraps(beside_its_face(wearer, ladder, theme), ladder)
        .child(said)
        .child(from)
}

fn beside_its_face(wearer: Wearer, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(design::face(wearer, ladder.avatar_inline, theme))
}

fn boxed(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .px(space::LG)
        .py(space::MD)
        .flex()
        .flex_col()
        .gap(space::XS)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
}

pub(crate) fn one_op(
    names: &Names,
    said: &Said,
    but: Option<usize>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let title = div().min_w_0().flex_1();
    let title = match said {
        Said::Described(told) => title
            .id("approval-op-title")
            .font_weight(FontWeight::MEDIUM)
            .child(told.title.clone()),
        Said::Unread(raw) => title
            .id("approval-op-unread")
            .text_color(theme.muted)
            .child(raw.why.clone()),
    };
    let vote = vote_badge(said, ladder, theme);
    let runs_on = words::runs_on(said.program(), said.vote());
    let runs_on = runs_on.map(|runs_on| quiet("approval-op-program", runs_on, ladder, theme));
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .text_type(ladder.secondary)
        .child(
            div()
                .flex()
                .items_start()
                .gap(space::SM)
                .child(title)
                .children(vote),
        )
        .children(runs_on)
        .child(facts(names, said, but, ladder, theme))
        .into_any_element()
}

pub(crate) fn vote_badge(said: &Said, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    said.vote()?;
    Some(tag(VOTE, words::YOUR_VOTE, ladder, theme))
}

pub(crate) fn tag(
    id: impl Into<ElementId>,
    word: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::badge(id, word, ladder, theme.foreground, theme.surface_raised)
        .when(!ladder.narrow, Styled::flex_none)
}

fn facts(names: &Names, said: &Said, but: Option<usize>, ladder: &Ladder, theme: &Theme) -> Div {
    let fact = |id: String, label: &str, value: &str| {
        div()
            .id(id)
            .max_w_full()
            .flex()
            .gap(space::XS)
            .map(|fact| design::wraps(fact, ladder))
            .child(
                div()
                    .flex_none()
                    .text_color(theme.muted)
                    .child(label.to_owned()),
            )
            .child(div().min_w_0().child(value.to_owned()))
    };
    let in_full = |label: &str, value: &str| fact("approval-op-in-full".to_owned(), label, value);
    let shown: Vec<Stateful<Div>> = match said {
        Said::Described(told) => {
            let own = told.facts.iter().enumerate();
            let own = own.filter(|(at, _)| Some(*at) != but).map(|(at, own)| {
                let id = format!("approval-op-field-{at}");
                fact(id, &own.label, &own.text(names))
            });
            let rest = told.in_full.iter();
            own.chain(rest.map(|rest| in_full(words::IN_FULL, rest)))
                .collect()
        }
        Said::Unread(raw) => (Some(&raw.payload).filter(|payload| !payload.is_empty()))
            .map(|payload| in_full(words::PAYLOAD, payload))
            .into_iter()
            .collect(),
    };
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::MD)
        .gap_y(space::XXS)
        .children(shown)
}

fn several(
    names: &Names,
    ops: &[Said],
    groups: &[Group],
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let boxes = groups.iter().map(|group| {
        let first = group.first();
        let place = quiet(
            "approval-ops-place",
            words::operation_places(&group.members),
            ladder,
            theme,
        );
        let act = one_op(names, &ops[first], group.varies, ladder, theme);
        let values = group.varies.map(|varies| {
            let each = group.members.iter().map(|at| {
                div()
                    .id(format!("approval-ops-value-{at}"))
                    .text_type(ladder.secondary)
                    .child(value(names, &ops[*at], varies))
                    .into_any_element()
            });
            columns(each.collect(), ladder).pt(space::XS)
        });
        boxed(format!("approval-ops-{first}"), theme)
            .child(place)
            .child(act)
            .children(values)
    });
    div()
        .id("approval-op")
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(together(ops.len(), ladder))
        .children(boxes)
        .into_any_element()
}

pub(crate) fn value(names: &Names, said: &Said, varies: usize) -> String {
    match said {
        Said::Described(told) => told.facts[varies].text(names),
        Said::Unread(raw) => raw.why.clone(),
    }
}

pub(crate) fn columns(cells: Vec<AnyElement>, ladder: &Ladder) -> Div {
    let one_column = ladder.touch || ladder.narrow;
    let rows = match one_column {
        true => cells.len(),
        false => cells.len().div_ceil(2),
    };
    let mut cells = cells.into_iter().peekable();
    let mut columns = Vec::new();
    while cells.peek().is_some() {
        let column = cells.by_ref().take(rows).collect::<Vec<_>>();
        columns.push(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XS)
                .children(column),
        );
    }
    div().flex().items_start().gap(space::MD).children(columns)
}

fn stopped(
    view: &Requests,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let names = view.names();
    let stop = view.answering.stop_of(shown.asked.n)?;
    let why = words::stopped(names, stop, &shown.asked.asks);
    Some(refusal("approval-stopped", why, ladder, theme))
}

pub(crate) fn refusal(
    id: impl Into<ElementId>,
    why: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(why)
}

fn verbs(
    view: &Requests,
    shown: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Option<Div> {
    if shown.actions.is_empty() {
        return None;
    }
    let acting = view.answering.acting_on(shown.asked.n);
    let stands = view.answering.stop_of(shown.asked.n);
    let stands = stands.map(|stop| stop.stands);
    let offered = shown.actions.iter().enumerate().filter(|(_, action)| {
        let ran = stands == Some(Stands::Unrecorded);
        !ran || action.label == approvals_contract::APPROVE
    });
    let buttons = offered.map(|(at, action)| {
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.act(at, cx));
        let kind = match at {
            0 => design::Kind::Primary,
            _ => design::Kind::Outline,
        };
        let label = match action.label == approvals_contract::APPROVE {
            true => words::approve_after(stands).to_owned(),
            false => action.label.clone(),
        };
        design::button(format!("approval-verb-{at}"), label, ladder, theme, press)
            .kind(kind)
            .busy(acting == Some(at))
            .into_any_element()
    });
    Some(verb_row(buttons.collect(), ladder))
}

pub(crate) fn verb_row(buttons: Vec<AnyElement>, ladder: &Ladder) -> Div {
    div()
        .flex()
        .gap(space::SM)
        .map(|verbs| match ladder.touch {
            true => verbs.flex_col().items_stretch(),
            false => verbs.flex_wrap(),
        })
        .children(buttons)
}

pub(crate) fn head(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text.into())
}

pub(crate) fn quiet(
    id: &'static str,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    div()
        .id(id)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text.into())
        .into_any_element()
}
