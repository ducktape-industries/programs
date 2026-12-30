//! The links of a thing as people here meet them: the line that says it is open outside, and the sheet
//! with each link, what ends it, how those asked for stand, and what makes another (README).
use files_sealed::settings::Shared;
use identity_contract::{EphemeralKey, ListedKey};
use view::design::{self, Kind, space};
use view::faces::Faces;
use view::prelude::*;
use view::{Div, FontWeight, Reread};
pub use vote_view::ui::Shown;

use crate::{
    Act, Asks, DAY_MS, DAYS, OpenLinks, Shares, Ways, acts, approval, close, open, password,
};

/// What opens the sheet, and its mark.
pub const CALLED: Words = crate::sentences::public_link;
pub const GLYPH: &str = "globe";

/// What the sheet is drawn from: the links, the settings that keep the reader's passwords, and the
/// faces of the people here.
#[derive(Clone, Copy)]
pub struct Drawn<'a> {
    pub links: &'a OpenLinks,
    pub shared: &'a Shared,
    pub faces: &'a Faces,
    pub shown: Shown<'a>,
}

/// The day a link opens until, and on its last one the hour too.
pub(crate) fn day(until: u64, now: u64) -> String {
    match until <= now.saturating_add(DAY_MS) {
        true => design::moment(until, now),
        false => design::day(until),
    }
}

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

pub fn sheet<V: Shares>(on: Drawn, cx: &mut Context<V>) -> Option<AnyElement> {
    let Drawn { links, shown, .. } = on;
    if !links.is_shown {
        return None;
    }
    let Shown { ladder, theme, .. } = shown;
    let name = links.thing.as_ref().map(|thing| thing.name.clone());
    let name = name.map(|name| design::row_caption(name, ladder, theme));
    let network = design::network_called(shown.chain);
    let ways = links.ways.ready();
    let has_page = links.page().is_some();
    let sharing = has_page.then(|| say!(sharing_a_link, network));
    let warns = (has_page || links.is_open()) && ways.is_some_and(|ways| ways.leads_home);
    let address = warns.then(|| say!(they_see_its_address, network));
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
        .child(public_access(links, shown))
        .children(sharing.map(|says| design::quiet(says, theme)))
        .children(address.map(|says| design::quiet(says, theme)))
        .children(standing(on, cx))
        .children(asked(on))
        .children(refused)
        .child(another(on, cx));
    let done = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| close(view, cx));
    let done = design::icon_button(
        "outside-close",
        design::icon("x", ladder.icon),
        say!(close_window),
        ladder,
        theme,
        done,
    );
    let title = design::heading("outside-head-title", CALLED, 2, theme)
        .text_type(ladder.title)
        .font_weight(FontWeight::MEDIUM)
        .flex_1()
        .min_w_0();
    let head = div().flex().items_center().child(title).child(done);
    let dismiss = cx.listener(|view: &mut V, _: &(), _, cx| close(view, cx));
    let sheet = design::sheet("outside-sheet", CALLED, ladder, theme)
        .on_dismiss(dismiss)
        .child(
            design::sheet_head("outside-head", theme)
                .child(head)
                .children(name),
        )
        .child(body);
    Some(sheet.into_any_element())
}

fn public_access(links: &OpenLinks, shown: Shown) -> Div {
    let status = &links.is_open;
    let failed = status.unread().is_some() || status.refused().is_some();
    let says = match status.ready() {
        _ if failed => say!(could_not_check_access),
        Some(true) => say!(shared_by_link),
        Some(false) => say!(no_active_links),
        None => say!(checking_access),
    };
    div().text_color(shown.theme.foreground).child(says)
}

/// Each link of the thing, or why they can't be read.
fn standing<V: Shares>(on: Drawn, cx: &mut Context<V>) -> Vec<Div> {
    let Drawn {
        links,
        shared,
        shown,
        ..
    } = on;
    let again = |view: &mut V| view.links().listed.try_anew();
    let mut rows: Vec<Div> = unread(("outside-links", &links.listed), again, shown, cx)
        .into_iter()
        .collect();
    let each = links.links().iter();
    rows.extend(each.map(|link| row(on, link, cx)));
    let mut open = links.links().iter().filter(|link| link.opens);
    let missing =
        links.page().is_some() && open.any(|link| password(shared, &link.key.key).is_none());
    if missing {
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

fn row<V: Shares>(on: Drawn, link: &ListedKey, cx: &mut Context<V>) -> Div {
    let Drawn {
        links,
        shared,
        shown,
        ..
    } = on;
    let Shown { ladder, theme, .. } = shown;
    let ways = links.ways.ready();
    let password = password(shared, &link.key.key);
    let is_kept = password.is_some();
    let says = div()
        .flex_1()
        .min_w_0()
        .child(design::row_title(stands(link, ways), ladder, theme))
        .children(ways.map(|ways| {
            let opened = opened_by(&link.key, ways, shown.reader, is_kept);
            design::row_caption(opened, ladder, theme)
        }));
    let password = password.filter(|_| link.opens);
    let address = password
        .zip(links.page())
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
    let until = link.key.until;
    let has_ended = ways.is_some_and(|ways| until <= ways.now);
    match (link.opens, has_ended) {
        (true, _) => {
            let day = ways.map_or_else(|| design::day(until), |ways| day(until, ways.now));
            say!(open_until, day)
        }
        (false, true) => say!(ended_on, day = design::day(until)),
        (false, false) => say!(opens_nothing_now).to_owned(),
    }
}

/// Whose link it is: the reader's own where her devices keep its password, also where the vote opened it
/// for her and identity names nobody.
pub(crate) fn opened_by(
    link: &EphemeralKey,
    ways: &Ways,
    reader: Option<u64>,
    is_kept: bool,
) -> String {
    let is_hers = is_kept | (link.by.is_some() & (link.by == reader));
    if is_hers {
        return say!(your_link).to_owned();
    }
    let Some(account) = link.by else {
        return say!(opened_with_approval).to_owned();
    };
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
    let mut open = links.links().iter().filter(|link| link.opens);
    let is_the_only_one = open.next().is_some() & open.next().is_none();
    let kind = match is_the_only_one & !links.makes_another {
        true => Kind::Primary,
        false => Kind::Outline,
    };
    design::button(control, say!(copy_link), shown.ladder, shown.theme, copy)
        .kind(kind)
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
    let ends_at_once = ways.ends(&link.key, shown.reader) || ways.pass_at_once();
    let says = match ends_at_once {
        true => design::Says {
            slide: say!(slide_to_end),
            done: say!(ending),
            glyph: "x",
        },
        false => design::Says {
            slide: say!(slide_to_ask_for_approval),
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
    let later = (!ends_at_once).then(|| approval::ends_later(ways, shown.reader));
    let words = [Some(say!(end_this_link).to_owned()), later];
    let words = words.into_iter().flatten();
    let words = words.chain([say!(what_was_read_stays).to_owned()]);
    let words: Vec<String> = words.collect();
    let asks = div().id("outside-ending").child(words.join(" "));
    let asked = div().flex().flex_col().gap(space::SM).p(space::MD);
    Some(
        asked
            .bg(theme.warning_soft)
            .child(asks)
            .child(design::slide_verbs(track, cancel, ladder)),
    )
}

/// What was asked for that would open or end a link of the thing.
fn asked(on: Drawn) -> Vec<Div> {
    let Some(ways) = on.links.ways.ready() else {
        return Vec::new();
    };
    let each = approval::asks(on.links, ways).into_iter();
    each.map(|ask| approval::stands(on, ask, ways)).collect()
}

/// What makes a link here, put away behind a press while one is open or asked for, or why none is made
/// from here.
fn another<V: Shares>(on: Drawn, cx: &mut Context<V>) -> Div {
    let Drawn { links, shown, .. } = on;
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
        return design::quiet(say!(no_new_links), theme);
    }
    if shown.reader.is_none() {
        return design::quiet(say!(needs_account, network), theme);
    }
    let has_one =
        links.has_an_open_one() || approval::waits_for_a_link(&approval::asks(links, ways));
    if has_one & !links.makes_another {
        let shows = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| {
            view.links().makes_another = true;
            cx.notify();
        });
        let shows = design::button(
            "outside-another",
            say!(make_another_link),
            ladder,
            theme,
            shows,
        )
        .kind(Kind::Outline)
        .small();
        return div().flex().child(shows);
    }
    let make = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| acts::make(view, cx));
    let opens_at_once = !ways.is_closed || ways.pass_at_once();
    let label = match opens_at_once {
        true => say!(make_link),
        false => vote_view::ui::ASK.said(),
    };
    let make = design::button("outside-make", label, ladder, theme, make)
        .kind(Kind::Primary)
        .enabled(links.acting.is_none())
        .busy(links.does(&Act::Makes));
    let comes = match opens_at_once {
        true => say!(it_opens_at_once).to_owned(),
        false => approval::comes_of_it(ways, shown.reader),
    };
    let make = div()
        .flex()
        .flex_col()
        .gap(space::SM)
        .child(div().flex().child(make))
        .child(design::quiet(comes, theme));
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .children(ways.is_closed.then(|| approval::who(on, ways)))
        .child(for_how_long(links, ways, shown, cx))
        .child(make)
}

fn for_how_long<V: Shares>(
    links: &OpenLinks,
    ways: &Ways,
    shown: Shown,
    cx: &mut Context<V>,
) -> Div {
    let pick = cx.processor(|view: &mut V, index: usize, _window, cx| {
        view.links().days = Some(index);
        cx.notify();
    });
    let choices = DAYS.map(|days| {
        let id = ElementId::Name(format!("outside-days-{days}").into());
        (id, SharedString::from(say!(for_days, days)))
    });
    let until = day(links.until(ways.now), ways.now);
    let until = say!(until_day_counted_from_now, day = until);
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
        .child(design::quiet(until, shown.theme))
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
