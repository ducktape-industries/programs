//! The screen: the lists with the request a row or a link opened beside them, or one at a time
//! where both do not fit, and the card of one request.
use approvals_contract::headline;
use view::accounts::{Names, Principal};
use view::design::{Ladder, LinkCard, LinkShows, Nav, Page, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::alike::Group;
use crate::answering::Press;
use crate::card::Card;
use crate::describe::{Asks, Fact, Said, Told};
use crate::guarded::Approves;
use crate::read::{Asked, Reply, Shown};
use crate::send::{self, Stands, Stop};
use crate::{Requests, Screen, gather, lists, sheet, signature, words};

const LIST: f32 = 400.;
const PANE_KEEPS: f32 = 440.;

pub(crate) const VOTE: &str = "approval-op-vote";
pub(crate) const COPY: &str = "approval-copy";

/// The view what is asked is drawn in: whose names it says, and where a copied value is answered.
#[derive(Clone, Copy)]
pub(crate) struct Within<'a> {
    pub(crate) view: &'a Requests,
    pub(crate) cx: &'a Context<'a, Requests>,
}

fn deciding(view: &Requests) -> bool {
    view.card.as_ref().is_some_and(|card| {
        card.get()
            .drawn()
            .is_some_and(|shown| shown.asked.asks.decision().is_some())
    })
}

pub(crate) fn screen(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let deciding = deciding(view);
    let docked = !deciding && cx.measure(|size| design::docks(size.width.into(), LIST, PANE_KEEPS));
    let nowhere = (view.visits).led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    if !docked {
        let page = match view.screen {
            Screen::Lists => lists::page(view, false, ladder, theme, cx),
            _ => pane(view, false, ladder, theme, cx),
        };
        return page.over_content(nowhere).into_any_element();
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
        .child(pane(view, true, ladder, theme, cx).over_content(nowhere));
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
        .child(showing(view, ladder, theme, cx))
        .children(scroll_end(ladder));
    let deciding = deciding(view);
    let title = if deciding {
        say!(decision)
    } else {
        say!(request)
    };
    design::page("approval-page", title, nav, ladder, theme).child(request)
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
    Nav::landed(1, step, say!(approvals), show)
}

fn nothing_picked(view: &Requests, nav: Nav, ladder: &Ladder, theme: &Theme) -> Page {
    let page = design::page("approval-page", say!(request), nav, ladder, theme);
    let tab = view.tab;
    let lists = view.listed();
    let lists = lists.filter(|lists| lists.walked_in(tab).is_some());
    let hint = lists.map(|lists| match lists.takes_ticks(tab) {
        true => say!(pick_request_to_read_it_or),
        false => say!(pick_request_to_read_it),
    });
    page.when_some(hint, |page, hint| {
        page.child(design::empty_state(
            "approval-none-picked",
            "circle-check",
            say!(nothing_picked),
            hint,
            ladder,
            theme,
        ))
    })
}

pub(crate) fn body(id: &'static str) -> Stateful<Div> {
    div().id(id).flex_1().min_h_0().overflow_y_scroll()
}

pub(crate) fn scroll_end(ladder: &Ladder) -> Option<Stateful<Div>> {
    ladder.touch.then(|| {
        div()
            .id("approval-scroll-end")
            .flex_none()
            .h(view::relative(0.5))
    })
}

fn reading(ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::coming("approvals-reading", say!(reading), ladder, theme)
        .inset()
        .head(design::Lead::Nothing)
        .facts(3)
        .said(3)
        .build()
        .into_any_element()
}

pub(crate) fn showing(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let Some(card) = view.card.as_ref().map(Entity::get) else {
        return reading(ladder, theme);
    };
    as_it_was_read(view, &card, ladder, theme, cx)
}

fn as_it_was_read(
    view: &Requests,
    card: &Card,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    if let Some(shown) = card.drawn() {
        if let Some(decision) = shown.asked.asks.decision() {
            return crate::decision::show(view, shown, decision, ladder, theme, cx);
        }
        return match view.titled {
            true => under_its_title(view, card, shown, ladder, theme, cx),
            false => alone(view, card, shown, ladder, theme, cx),
        };
    }
    match &*card.read {
        Loadable::Failed(refusal) => {
            let retry =
                cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.read_again(cx));
            design::refused("approval", design::sentence(refusal), ladder, theme, retry)
                .into_any_element()
        }
        Loadable::Ready(_) | Loadable::Reloading(..) => design::empty_state(
            "no-such-approval",
            "circle-check",
            say!(no_such_approval),
            say!(this_network_holds_no_approval),
            ladder,
            theme,
        )
        .into_any_element(),
        Loadable::Idle | Loadable::Loading(_) => reading(ladder, theme),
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
    let asks = &*shown.asked.asks;
    let whole = asks.is_told_whole_in_a_card(names);
    let signed = shown.signed(view.reader);
    let answered = answered_beside(names, shown, |reply| {
        Some(reply.by) != view.reader && Some(reply) != signed
    });
    let answer = answer(view, card, shown, ladder, theme, cx);
    let full = |headed| operations(Within { view, cx }, &shown.asked, headed, ladder, theme);
    let (told, controls, details) = match whole {
        true => (full(true), answer, None),
        false => {
            let details = card.unfolds_details.then(|| full(false));
            let press =
                cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.toggle_details(cx));
            let button = design::button("approval-details", say!(details), ladder, theme, press)
                .kind(design::Kind::Quiet)
                .folds(card.unfolds_details)
                .into_any_element();
            // A signature has no width of its own: it takes what Details leaves of the row.
            let answer = answer.map(|answer| match signed.is_some() && !ladder.touch {
                true => div()
                    .flex_1()
                    .min_w(px(signature::NARROWEST_CARD))
                    .child(answer)
                    .into_any_element(),
                false => answer,
            });
            let row = answer.into_iter().chain([button]).collect();
            // Stretched, Details would centre itself in the room kept for the signature.
            let controls = verb_row(row, ladder)
                .when(!ladder.touch, Styled::items_start)
                .into_any_element();
            (summed(view, asks, ladder, theme), Some(controls), details)
        }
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
        .pb(space::XS)
        .children(under_the_headline(&shown.asked.why))
        .child(view.once_named(
            by(view, shown.asked.asker, &answered, ladder, theme),
            shown.names_beside_its_asker(),
        ))
        .children(refused(shown, ladder, theme))
        .children(origin(view, card, shown, ladder, theme, cx))
        .child(told)
        .children(stopped(
            view,
            "approval-stopped",
            &shown.asked,
            ladder,
            theme,
        ))
        .children(controls)
        .children(details)
        .into_any_element()
}

fn summed(view: &Requests, asks: &Asks, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let names = view.names();
    let line = |said: &Said, count, but| {
        let text = words::summed(names, count, said, but).replace(['\r', '\n'], " ");
        let line = div().min_w_0().flex_none().truncate().child(text);
        view.once_named(line, said.accounts())
    };
    let summary = boxed("approval-summed", theme)
        .text_type(ladder.secondary)
        .text_color(theme.foreground);
    match asks {
        Asks::Decision(_) => summary,
        Asks::One(said) => {
            let vote = said
                .vote()
                .map(|_| tag("approval-summary-vote", say!(your_vote), ladder, theme));
            summary.children(vote).child(line(said, None, None))
        }
        Asks::Several { ops, groups } => {
            let each = groups
                .iter()
                .map(|group| line(&ops[group.first()], Some(group.members.len()), group.varies));
            let lines = Asks::CARD_LINES as f32;
            let height = ladder.secondary.line_h() * lines + space::XS * (lines - 1.);
            let list = div()
                .id("approval-summary-lines")
                .flex()
                .flex_col()
                .gap(space::XS)
                .max_h(height)
                .overflow_y_scroll()
                .children(each);
            summary.child(together(ops.len(), ladder)).child(list)
        }
    }
    .into_any_element()
}

fn together(count: usize, ladder: &Ladder) -> Div {
    div()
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
        let declined = shown.declined();
        let declined =
            declined.map(|reply| words::answered_by(&reply.answered, &called(names, reply.by)));
        let said = declined.map_or_else(
            || words::ended_as(&status.word),
            |said| design::capital(&said),
        );
        let badge = design::status("approval-badge", said, tone(status.tone), theme);
        let who = shown.declined().map(|reply| reply.by);
        view.once_named(badge.text_type(ladder.secondary), who)
    });
    let standing = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::MD)
        .gap_y(space::XS)
        .children(badge)
        .child(view.once_named(
            by(
                view,
                shown.asked.asker,
                &standing(names, shown, view.reader),
                ladder,
                theme,
            ),
            shown.names_beside_its_asker(),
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
                .child(standing)
                .children(refused(shown, ladder, theme)),
        )
        .child(copy_link(view, ladder, theme, cx));
    let head = div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .p(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(told)
        .children(origin(view, card, shown, ladder, theme, cx));
    let asks = operations(Within { view, cx }, &shown.asked, true, ladder, theme);
    let stopped = stopped(view, "approval-stopped", &shown.asked, ladder, theme);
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
        .children(stopped.map(|said| said.px(space::BLOCK).pb(space::BLOCK)))
        .children(
            answer(view, card, shown, ladder, theme, cx)
                .map(|answer| div().px(space::BLOCK).pb(space::BLOCK).child(answer)),
        )
        .into_any_element()
}

/// `headed` says the line that the ops go through together, unless a summary above already does.
fn operations(
    within: Within<'_>,
    asked: &Asked,
    headed: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let n = asked.n;
    match &*asked.asks {
        Asks::Decision(_) => div().into_any_element(),
        Asks::One(said) => {
            let op = one_op(within, &n.to_string(), said, None, ladder, theme);
            let sends = said.told().is_some_and(|told| told.sent.is_some());
            let place = match sends {
                true => div().id("approval-op"),
                false => boxed("approval-op", theme),
            };
            place.child(op).into_any_element()
        }
        Asks::Several { ops, groups } => several(within, n, ops, groups, headed, ladder, theme),
    }
}

fn refused(shown: &Shown, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let why = shown.refused.as_deref()?;
    let said = div()
        .id("approval-refused-why")
        .text_type(ladder.secondary)
        .text_color(theme.danger);
    Some(said.child(words::refused_after_the_vote(why)))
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
    let caption = words::came_from(view.standings.answer(link));
    let drawn = LinkCard {
        link,
        label: origin_said(view, link),
        caption: Some(&caption),
        standing: None,
        unfolded: card.unfolds_origin,
        shows: LinkShows::Framed(frame_h),
        arriving: false,
        slim: false,
    };
    let open = open_beside(link, cx);
    let drawn = design::link_card("approval-origin", drawn, ladder, theme, toggle, open);
    Some(div().bg(theme.background).child(drawn))
}

/// What an origin reads as: its name, or its whole link where nothing here names it, for whoever signs
/// is to see whose it is. None while its name is on its way.
fn origin_said<'a>(view: &'a Requests, link: &'a str) -> Option<&'a str> {
    let said = || view.origins.label(link).unwrap_or(link);
    (!view.origins.is_coming(link)).then(said)
}

pub(crate) fn open_beside(
    link: &str,
    cx: &Context<Requests>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let link = link.to_owned();
    cx.listener(move |_: &mut Requests, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link))
}

fn frame_h(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

pub(crate) fn copy_link(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> impl IntoElement + use<> {
    let copy = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.copy_link(cx));
    let answer = view.copied.of(COPY, cx);
    design::icon_button(
        COPY,
        design::done_icon("link", say!(copied), answer, ladder.icon, theme),
        say!(copy_link),
        ladder,
        theme,
        copy,
    )
}

fn standing(names: &Names, shown: &Shown, reader: Option<u64>) -> String {
    let said_elsewhere = [shown.signed(reader), shown.declined()];
    let answers = answered_beside(names, shown, |reply| !said_elsewhere.contains(&Some(reply)));
    let passes = shown.passed_on.iter();
    let passes = passes.map(|by| format!(" · {}", words::passed_on_by(&called(names, *by))));
    let passes: String = passes.collect();
    let is_asked = reader.is_some_and(|reader| shown.waits_on.contains(&reader));
    let waits = match (shown.waits | is_asked, shown.waits_on.as_slice()) {
        (true, _) => Some(say!(waits_for_you).to_owned()),
        (false, []) => None,
        (false, on) => {
            let on: Vec<String> = on.iter().map(|account| called(names, *account)).collect();
            Some(words::waits_for(&on))
        }
    };
    let waits = waits.map(|said| format!(" · {said}")).unwrap_or_default();
    format!("{passes}{answers}{waits}")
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
            let signed_by = signed.by;
            let signer = called(names, signed_by);
            let signed = signature::Signed {
                name: &signer,
                said: words::answered_by(&signed.answered, &signer),
                caption: match signed.at.map(told) {
                    Some(when) => format!("{signer} · {when}"),
                    None => signer.clone(),
                },
                is_new,
            };
            let drawn = signature::signature(signed, ladder, theme);
            view.once_named(div().child(drawn), [signed_by])
                .into_any_element()
        }
        (None, None) => return None,
    };
    let agreed = (shown.agreed_to).map(|by| from_now_on(view, by, ladder, theme));
    let place = div()
        .id("approval-answer")
        .min_h(card.answers_height(ladder))
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(
            div()
                .id("approval-answer-now")
                .min_h(signature::height(ladder))
                .child(held),
        )
        .children(agreed);
    Some(place.into_any_element())
}

/// Whose requests are done unasked since the answer above, and where that is turned off.
fn from_now_on(view: &Requests, by: u64, ladder: &Ladder, theme: &Theme) -> Div {
    let said = words::asks_no_more(&called(view.names(), by));
    let said = quiet("approval-agreed", said, ladder, theme);
    let settings = view.agreements_link().map(|link| {
        let label = say!(turn_it_off_in_settings);
        design::link("approval-agreed-settings", label, link, ladder, theme)
            .text_color(theme.foreground)
    });
    let line = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(space::SM)
        .child(said)
        .children(settings);
    view.once_named(line, [by])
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
    names.spoken(&Principal::Account(account))
}

pub(crate) fn by(view: &Requests, asker: u64, rest: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let asked = format!("{}{rest}", words::byline(view.names(), asker));
    beside_its_face(view, asker, ladder, theme).child(div().min_w_0().child(asked))
}

pub(crate) fn by_in_a_row(
    view: &Requests,
    asker: u64,
    from: Option<&str>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let from = from.map(|from| format!(" · {from}")).unwrap_or_default();
    let asked = format!("{}{from}", words::byline(view.names(), asker));
    let asked = design::one_line(div().flex_1().min_w_0(), ladder).child(asked);
    beside_its_face(view, asker, ladder, theme).child(asked)
}

pub(crate) fn by_with_its_origin(
    view: &Requests,
    asked: &Asked,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Requests>,
) -> Div {
    let asker = asked.asker;
    let Some(link) = &asked.from else {
        return by(view, asker, "", ladder, theme);
    };
    let origin = origin_said(view, link).map_or_else(|| view.origins.place(link), str::to_owned);
    let said = format!("{} ·", words::byline(view.names(), asker));
    let hovered = theme.foreground;
    let from = div()
        .id(format!("approval-from-{}", asked.n))
        .min_w_0()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .hover(move |style| style.text_color(hovered).text_decoration_1())
        .child(design::one_line(div().min_w_0(), ladder).child(origin.clone()));
    let from = design::pressed(from, ladder)
        .resource(link.to_owned())
        .role(Role::Link)
        .aria_label(words::open_origin(&origin))
        .focusable()
        .on_click(open_beside(link, cx));
    let said = div().when(!ladder.narrow, Styled::flex_none).child(said);
    design::wraps(beside_its_face(view, asker, ladder, theme), ladder)
        .child(said)
        .child(from)
}

pub(crate) fn beside_its_face(
    view: &Requests,
    account: u64,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let wearer = view.accounts.faces().of(account);
    let line = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(design::face(wearer, ladder.avatar_inline, theme));
    view.once_named(line, [account])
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

/// One op written out. `place` tells it from every other op on the screen, for the values in it that
/// a press copies.
pub(crate) fn one_op(
    within: Within<'_>,
    place: &str,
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
    let sends = (said.told()).and_then(|told| Some((told, told.sent.as_deref()?)));
    let told = match sends {
        Some((told, sent)) => {
            let beside = signed_beside(within, place, told, ladder, theme);
            sheet::sheet(sent, beside, ladder, theme)
        }
        None => facts(within, place, said, but, ladder, theme),
    };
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
        .child(told)
        .into_any_element()
}

pub(crate) fn vote_badge(said: &Said, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    said.vote()?;
    Some(tag(VOTE, say!(your_vote), ladder, theme))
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

/// What an op that has sent a text is signed with beside that text.
fn signed_beside(
    within: Within<'_>,
    place: &str,
    told: &Told,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let drawn = |at: usize, fact: &Fact| {
        let drawn = value(within, format!("{place}-{at}"), fact, ladder, theme);
        let drawn = within.view.once_named(div().child(drawn), fact.accounts());
        drawn.into_any_element()
    };
    let rest = told.in_full.iter();
    let rest = rest.map(|rest| {
        let (label, in_text) = (say!(in_full), say!(in_full_in_text));
        in_full(within, place, [label, in_text], rest, ladder, theme)
    });
    sheet::rows(&told.facts, drawn, ladder, theme).children(rest)
}

fn labelled(
    id: String,
    label: &str,
    value: AnyElement,
    is_to_copy: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .max_w_full()
        .flex()
        .map(|fact| match is_to_copy && ladder.touch {
            true => fact.flex_col(),
            false => {
                design::wraps(fact.gap(space::XS), ladder).when(ladder.touch, Styled::items_center)
            }
        })
        .child(
            div()
                .flex_none()
                .text_color(theme.muted)
                .child(label.to_owned()),
        )
        .child(value)
}

/// What a description cuts short, whole, under its label and what a copy of it is called.
fn in_full(
    within: Within<'_>,
    place: &str,
    [label, in_text]: [&str; 2],
    whole: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = format!("{place}-in-full");
    let (in_text, whole) = (in_text.to_owned(), whole.to_owned());
    let whole = copied(within, id, in_text, whole, ladder, theme);
    let id = "approval-op-in-full".to_owned();
    labelled(id, label, whole, true, ladder, theme)
}

fn facts(
    within: Within<'_>,
    place: &str,
    said: &Said,
    but: Option<usize>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let in_full =
        |words: [&str; 2], whole: &str| in_full(within, place, words, whole, ladder, theme);
    let shown: Vec<Stateful<Div>> = match said {
        Said::Described(told) => {
            let own = told.facts.iter().enumerate();
            let own = own.filter(|(at, _)| Some(*at) != but).map(|(at, own)| {
                let id = format!("approval-op-field-{at}");
                let place = format!("{place}-{at}");
                let drawn = value(within, place, own, ladder, theme);
                let drawn = labelled(id, &own.label, drawn, own.is_to_copy(), ladder, theme);
                within.view.once_named(drawn, own.accounts())
            });
            let rest = told.in_full.iter();
            own.chain(rest.map(|rest| in_full([say!(in_full), say!(in_full_in_text)], rest)))
                .collect()
        }
        Said::Unread(raw) => (Some(&raw.payload).filter(|payload| !payload.is_empty()))
            .map(|payload| in_full([say!(its_bytes), say!(its_bytes_in_text)], payload))
            .into_iter()
            .collect(),
    };
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::MD)
        .gap_y(space::XXS)
        .when(ladder.touch, Styled::items_center)
        .children(shown)
}

/// A fact's value: one a signer takes elsewhere to compare is copied by a press on it.
fn value(
    within: Within<'_>,
    place: String,
    fact: &Fact,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let said = fact.text(within.view.names());
    let link = fact.link(within.view.chain.as_deref());
    match (link, fact.is_to_copy()) {
        (Some(link), _) => opened(within, place, link, said, ladder, theme),
        (None, true) => {
            let whole = copied(
                within,
                place,
                fact.label.to_lowercase(),
                said,
                ladder,
                theme,
            );
            match fact.key(within.view.names()) {
                Some(key) => div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(key)
                    .child(whole)
                    .into_any_element(),
                None => whole,
            }
        }
        (None, false) => {
            let said = div().min_w_0().child(said);
            let said = within.view.once_named(said, fact.accounts());
            said.into_any_element()
        }
    }
}

fn opened(
    Within { cx, .. }: Within<'_>,
    place: String,
    link: String,
    said: String,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let hovered = theme.muted;
    let open = open_beside(&link, cx);
    let item = div()
        .id(format!("approval-item-{place}"))
        .min_w_0()
        .when(ladder.touch, |item| {
            item.min_h(ladder.hit).flex().items_center()
        })
        .text_decoration_1()
        .hover(move |style| style.text_color(hovered))
        .child(div().min_w_0().child(said.clone()));
    design::pressed(item, ladder)
        .resource(link)
        .role(Role::Link)
        .aria_label(words::open(&said))
        .focusable()
        .on_click(open)
        .into_any_element()
}

fn copied(
    Within { view, cx }: Within<'_>,
    place: String,
    what: String,
    value: String,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    design::value_to_copy(format!("{COPY}-{place}"), what, value, ladder, theme)
        .copies(&view.copied, |view: &mut Requests| &mut view.copied, cx)
        .into_any_element()
}

/// What tells one of a run of alike ops from the others.
pub(crate) fn varying(
    within: Within<'_>,
    place: &str,
    said: &Said,
    varies: usize,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match said {
        Said::Described(told) => {
            let place = format!("{place}-{varies}");
            value(within, place, &told.facts[varies], ladder, theme)
        }
        Said::Unread(raw) => {
            let why = div().min_w_0().child(raw.why.clone());
            why.into_any_element()
        }
    }
}

fn several(
    within: Within<'_>,
    n: u64,
    ops: &[Said],
    groups: &[Group],
    headed: bool,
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
        let place_of = |at: usize| format!("{n}-{at}");
        let act = one_op(
            within,
            &place_of(first),
            &ops[first],
            group.varies,
            ladder,
            theme,
        );
        let values = group.varies.map(|varies| {
            let each = group.members.iter().map(|at| {
                div()
                    .id(format!("approval-ops-value-{at}"))
                    .text_type(ladder.secondary)
                    .child(varying(
                        within,
                        &place_of(*at),
                        &ops[*at],
                        varies,
                        ladder,
                        theme,
                    ))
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
        .children(headed.then(|| together(ops.len(), ladder)))
        .children(boxes)
        .into_any_element()
}

pub(crate) fn varying_words(names: &Names, said: &Said, varies: usize) -> String {
    match said {
        Said::Described(told) => told.facts[varies].summary(names),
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

pub(crate) fn stopped(
    view: &Requests,
    id: impl Into<ElementId>,
    asked: &Asked,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let stop = view.answering.stop_of(asked.n)?;
    let why = words::stopped(view.names(), stop, &asked.asks);
    let why = refusal(id, why, ladder, theme);
    Some(view.once_named(why, asked.asks.accounts()))
}

/// The button that names whom a request is passed on to.
pub(crate) fn asks_whom(view: &Requests, stop: &Stop, button: impl IntoElement) -> AnyElement {
    let button = view.once_named(div().child(button), stop.names());
    button.into_any_element()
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
    let is_free = acting.is_none() && !view.answering.is_sending();
    let stop = view.answering.stop_of(shown.asked.n);
    let stands = stop.map(|stop| stop.stands);
    let button = |press: Press, id: String, label: String, kind: design::Kind| {
        let send =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.act(press, cx));
        let is_going = acting == Some(press);
        design::button(id, label, ladder, theme, send)
            .kind(kind)
            .busy(is_going)
            .enabled(is_going || is_free)
            .into_any_element()
    };
    let elsewhere = approves_elsewhere(view, ladder, theme);
    let offered = shown.actions.iter().enumerate().filter(|(_, action)| {
        let approves = send::is_a_yes(action);
        match stands {
            _ if approves && elsewhere.is_some() => false,
            Some(Stands::Unrecorded) => action.label == approvals_contract::APPROVE,
            Some(Stands::NeedsAnother) => !approves,
            _ => true,
        }
    });
    let asks = stop.filter(|stop| !stop.needs.is_empty()).map(|stop| {
        let id = "approval-pass-on".to_owned();
        let label = words::ask(&stop.whom(view.names()));
        let button = button(Press::PassOn, id, label, design::Kind::Primary);
        asks_whom(view, stop, button)
    });
    let mut buttons: Vec<AnyElement> = asks.into_iter().collect();
    for (at, action) in offered {
        let kind = match at {
            0 => design::Kind::Primary,
            _ => design::Kind::Outline,
        };
        let agrees_to = send::agrees_to(action);
        let label = match (action.label.as_str(), agrees_to) {
            (approvals_contract::APPROVE, _) => words::approve_after(stands).to_owned(),
            (_, Some(by)) => words::always_approve(&called(view.names(), by)),
            (label, None) => words::answer(label),
        };
        let id = format!("approval-verb-{at}");
        let button = button(Press::Offered(at), id, label, kind);
        buttons.push(match agrees_to {
            Some(by) => view
                .once_named(div().child(button), [by])
                .into_any_element(),
            None => button,
        });
    }
    Some(under(elsewhere, verb_row(buttons, ladder)))
}

/// Why this device approves nothing for the reader, and which of their keys do.
pub(crate) fn approves_elsewhere(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    match view.guarded.approves() {
        Approves::Elsewhere { why } => Some(quiet("approval-elsewhere", why, ladder, theme)),
        Approves::WithAnyKey | Approves::OnceChecked => None,
    }
}

pub(crate) fn under(said: Option<AnyElement>, verbs: Div) -> Div {
    match said {
        Some(said) => div()
            .flex()
            .flex_col()
            .gap(space::MD)
            .child(said)
            .child(verbs),
        None => verbs,
    }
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
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
}

pub(crate) fn quiet(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    div()
        .id(id)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
        .into_any_element()
}
