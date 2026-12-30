//! The links of a thing as people here meet them: the line that says it is open outside, and the sheet
//! with each link, what ends it, and what makes another (README).
use files_sealed::settings::Shared;
use identity_contract::{EphemeralKey, ListedKey};
use view::design::{self, Kind, space};
use view::prelude::*;
use view::{Div, Reread};
use vote_view::open::Vote;
pub use vote_view::ui::Shown;

use crate::{Act, Asks, DAYS, OpenLinks, Shares, Ways, acts, close, open, password};

/// What opens the sheet, and its mark.
pub const CALLED: Words = crate::sentences::show_outside;
pub const GLYPH: &str = "globe";

/// Over the thing while a link opens it, so that nobody's work is read outside without its people
/// here knowing.
pub fn line<V: Shares>(links: &OpenLinks, shown: Shown, cx: &mut Context<V>) -> Option<AnyElement> {
    if !links.is_open() {
        return None;
    }
    let Shown { ladder, theme, .. } = shown;
    let sees = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| open(view, cx));
    let sees = design::button("outside-see", say!(see_links), ladder, theme, sees)
        .kind(Kind::Outline)
        .small();
    let says = div()
        .id("outside-line")
        .px(space::BLOCK)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(design::icon(GLYPH, ladder.icon_row).text_color(theme.muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(say!(anyone_with_link_sees_this)),
        )
        .child(div().flex_none().child(sees));
    Some(says.into_any_element())
}

pub fn sheet<V: Shares>(
    links: &OpenLinks,
    shared: &Shared,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    if !links.is_shown {
        return None;
    }
    let Shown { ladder, theme, .. } = shown;
    let network = design::network_called(shown.chain);
    let refused = links.refused.clone().map(|why| {
        design::alerted(div().id("outside-refused"))
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(why)
    });
    let body = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .p(space::BLOCK)
        .child(design::quiet(say!(who_has_link_sees, network), theme))
        .children(standing(links, shared, shown, cx))
        .children(voted(links, shown))
        .children(refused)
        .child(another(links, shown, cx));
    let dismiss = cx.listener(|view: &mut V, _: &(), _, cx| close(view, cx));
    let sheet = design::sheet("outside-sheet", CALLED, ladder, theme)
        .on_dismiss(dismiss)
        .child(design::sheet_title("outside-head", CALLED, ladder, theme))
        .child(body);
    Some(sheet.into_any_element())
}

/// Each link of the thing, or why they can't be read.
fn standing<V: Shares>(
    links: &OpenLinks,
    shared: &Shared,
    shown: Shown,
    cx: &mut Context<V>,
) -> Vec<Div> {
    let again = |view: &mut V| view.links().listed.try_anew();
    let mut rows: Vec<Div> = unread(("outside-links", &links.listed), again, shown, cx)
        .into_iter()
        .collect();
    let each = links.links().iter();
    rows.extend(each.map(|link| row(links, link, shared, shown, cx)));
    let mut open = links.links().iter().filter(|link| link.opens);
    if open.any(|link| password(shared, &link.key.key).is_none()) {
        rows.push(design::quiet(say!(only_its_maker_copies_it), shown.theme));
    }
    if links.listed.ready().is_some_and(|listed| listed.is_cut) {
        let more = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| crate::shows_more(view, cx));
        let more = design::button(
            "outside-more",
            say!(show_more),
            shown.ladder,
            shown.theme,
            more,
        )
        .kind(Kind::Quiet)
        .small();
        rows.push(div().flex().child(more));
    }
    rows
}

fn row<V: Shares>(
    links: &OpenLinks,
    link: &ListedKey,
    shared: &Shared,
    shown: Shown,
    cx: &mut Context<V>,
) -> Div {
    let Shown { ladder, theme, .. } = shown;
    let ways = links.ways.ready();
    let says = div()
        .flex_1()
        .min_w_0()
        .child(design::row_title(stands(link, ways), ladder, theme))
        .children(ways.map(|ways| {
            let opened = opened_by(&link.key, ways, shown.reader);
            design::row_caption(opened, ladder, theme)
        }));
    let password = password(shared, &link.key.key).filter(|_| link.opens);
    let page = ways.and_then(|ways| ways.page.as_ref());
    let address = password
        .zip(page)
        .and_then(|(word, page)| acts::link(page, shown.chain, &link.key.place, &word));
    let copies = address.map(|address| copies(links, &link.key.key, address, shown, cx));
    let ends = ways.and_then(|ways| ends(links, link, ways, shown, cx));
    let head = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(says)
        .children(copies)
        .children(ends);
    let asks = ways.and_then(|ways| asks_first(links, link, ways, shown, cx));
    div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(head)
        .children(asks)
}

pub(crate) fn stands(link: &ListedKey, ways: Option<&Ways>) -> String {
    let day = design::day(link.key.until);
    let has_ended = ways.is_some_and(|ways| link.key.until <= ways.now);
    match (link.opens, has_ended) {
        (true, _) => say!(open_until, day),
        (false, true) => say!(ended_on, day),
        (false, false) => say!(opens_nothing_now).to_owned(),
    }
}

pub(crate) fn opened_by(link: &EphemeralKey, ways: &Ways, reader: Option<u64>) -> String {
    let Some(account) = link.by else {
        return say!(opened_by_validators).to_owned();
    };
    if Some(account) == reader {
        return say!(opened_by_you).to_owned();
    }
    match ways.names.get(&account) {
        Some(name) => say!(opened_by, name),
        None => say!(opened_by_account, account),
    }
}

fn copies<V: Shares>(
    links: &OpenLinks,
    key: &[u8],
    address: String,
    shown: Shown,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let control = format!("outside-copy-{}", abi::hex(key));
    let answer = links.answers.of(&control, cx);
    let at = control.clone();
    let copy = cx.listener(move |_: &mut V, _: &ClickEvent, _, cx| {
        let (address, at) = (address.clone(), at.clone());
        design::copies(address, at, |view: &mut V| &mut view.links().answers, cx);
    });
    design::button(control, say!(copy_link), shown.ladder, shown.theme, copy)
        .kind(Kind::Outline)
        .small()
        .result(say!(copied), answer)
}

/// The press that ends an open link, once asked, or takes an ended one off the list.
fn ends<V: Shares>(
    links: &OpenLinks,
    link: &ListedKey,
    ways: &Ways,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let Shown { ladder, theme, .. } = shown;
    let key = link.key.key.clone();
    let id = format!("outside-end-{}", abi::hex(&key));
    let is_acting = links.acting.is_some();
    if !link.opens {
        let is_hers_to_clear = ways.ends(&link.key, shown.reader);
        let is_on_its_way = links.does(&Act::Ends(key.clone()));
        let clear = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
            acts::end(view, key.clone(), cx);
        });
        let clear = design::button(id, say!(clear_link), ladder, theme, clear)
            .kind(Kind::Quiet)
            .small()
            .enabled(!is_acting)
            .busy(is_on_its_way);
        return is_hers_to_clear.then(|| clear.into_any_element());
    }
    let asked = links.asked(&ways.votes.votes);
    let is_voted_on = asked.iter().any(|(asks, _)| *asks == Asks::Ends(&key));
    let is_offered = ways.gets_ended(&link.key, shown.reader) & !is_voted_on;
    let asks = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        view.links().ends = Some(key.clone());
        cx.notify();
    });
    let end = design::button(id, say!(end_link), ladder, theme, asks)
        .kind(Kind::Quiet)
        .small()
        .enabled(!is_acting);
    is_offered.then(|| end.into_any_element())
}

fn asks_first<V: Shares>(
    links: &OpenLinks,
    link: &ListedKey,
    ways: &Ways,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<Div> {
    let Shown { ladder, theme, .. } = shown;
    let key = link.key.key.clone();
    if !link.opens | (links.ends.as_ref() != Some(&key)) {
        return None;
    }
    let is_on_its_way = links.does(&Act::Ends(key.clone()));
    let says = match ways.ends(&link.key, shown.reader) {
        true => design::Says {
            slide: say!(slide_to_end),
            done: say!(ending),
            glyph: "x",
        },
        false => design::Says {
            slide: say!(slide_to_ask_validators),
            done: say!(asking),
            glyph: "x",
        },
    };
    let track = design::slide_to(
        "outside-end-confirm",
        says,
        (links.slid, is_on_its_way),
        ladder,
        theme,
        cx,
        |view: &mut V| &mut view.links().slid,
        move |view, _, cx| acts::end(view, key.clone(), cx),
    );
    let cancel = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| {
        view.links().ends = None;
        cx.notify();
    });
    let cancel = design::button("outside-end-cancel", say!(cancel), ladder, theme, cancel)
        .kind(Kind::Quiet)
        .enabled(!is_on_its_way);
    let asks = div().id("outside-ending").child(format!(
        "{} {}",
        say!(end_this_link),
        say!(what_was_read_stays)
    ));
    let asked = div().flex().flex_col().gap(space::SM).p(space::MD);
    Some(
        asked
            .bg(theme.warning_soft)
            .child(asks)
            .child(design::slide_verbs(track, cancel, ladder)),
    )
}

/// The votes that would open or end a link of the thing.
fn voted(links: &OpenLinks, shown: Shown) -> Vec<Div> {
    let Some(ways) = links.ways.ready() else {
        return Vec::new();
    };
    let each = links.asked(&ways.votes.votes).into_iter();
    each.map(|(asks, vote)| {
        let page = vote_page(shown.chain, vote);
        vote_view::ui::open(would(&asks), vote, ways.votes.needed, page, shown)
    })
    .collect()
}

fn vote_page(chain: &str, vote: &Vote) -> Option<String> {
    ducklink::mint(chain, valset_contract::PROGRAM, &["vote", &vote.id])
}

pub(crate) fn would(asks: &Asks) -> String {
    match asks {
        Asks::Opens { until } => {
            let day = design::day(*until);
            say!(opens_link_until, day)
        }
        Asks::Ends(_) => say!(ends_link).to_owned(),
    }
}

/// What makes another link here, or why none is made from here.
fn another<V: Shares>(links: &OpenLinks, shown: Shown, cx: &mut Context<V>) -> Div {
    let Shown { ladder, theme, .. } = shown;
    let network = design::network_called(shown.chain);
    let Some(ways) = links.ways.ready() else {
        let again = |view: &mut V| view.links().ways.try_anew();
        let unread = unread(("outside-ways", &links.ways), again, shown, cx);
        let reading = say!(reading_what_link_takes);
        let reading = || div().child(design::reading("outside-reading", reading, theme));
        return unread.unwrap_or_else(reading);
    };
    if ways.page.is_none() {
        return design::quiet(say!(no_page_opens_links, network), theme);
    }
    if shown.reader.is_none() {
        return design::quiet(say!(needs_account, network), theme);
    }
    let column = div().flex().flex_col().gap(space::MD);
    let make = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| acts::make(view, cx));
    let label = match ways.is_closed {
        true => say!(ask_validators),
        false => say!(make_link),
    };
    let make = design::button("outside-make", label, ladder, theme, make)
        .kind(Kind::Primary)
        .enabled(links.acting.is_none())
        .busy(links.does(&Act::Makes));
    let make = div().flex().child(make);
    match ways.is_closed {
        true => column
            .child(design::quiet(say!(validators_decide, network), theme))
            .child(for_how_long(links, shown, cx))
            .child(vote_view::ui::starts(make, shown)),
        false => column.child(for_how_long(links, shown, cx)).child(make),
    }
}

fn for_how_long<V: Shares>(links: &OpenLinks, shown: Shown, cx: &mut Context<V>) -> Div {
    let pick = cx.processor(|view: &mut V, index: usize, _window, cx| {
        view.links().days = Some(index);
        cx.notify();
    });
    let choices = DAYS.map(|days| {
        let id = ElementId::Name(format!("outside-days-{days}").into());
        (id, SharedString::from(say!(for_days, days)))
    });
    let label = say!(open_for);
    let picked = Some(links.days());
    let days = design::segmented(
        "outside-days",
        label,
        shown.ladder,
        shown.theme,
        picked,
        choices,
        pick,
    );
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(design::quiet(label, shown.theme))
        .child(days)
}

/// Why a slot of the sheet was not read, and the press that reads it again.
fn unread<V: Shares, T>(
    (name, slot): (&str, &Reread<T>),
    try_anew: impl Fn(&mut V) + 'static,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<Div> {
    let Shown { ladder, theme, .. } = shown;
    let why = design::sentence(slot.unread()?);
    let said = match slot.is_tried() {
        true => design::refused_again(name, why, ladder, theme),
        false => {
            let again = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
                try_anew(view);
                crate::reads_ways_anew(view, cx);
                cx.notify();
            });
            design::refused(name, why, ladder, theme, again)
        }
    };
    Some(div().child(said.px_0()))
}
