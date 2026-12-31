//! What stands outside the network and is linked here: what it is called and how it stands, the way to open it
//! where it is, the places here that link it, and what people say of it.
use conversation::frame::{self, Given};
use feeds_contract::{LinkedAt, Picture, Thing};
use view::design::{self, Kind};
use view::picture::{fit, in_its_shape};
use view::pictures::blob_get_id;
use view::prelude::*;
use view::{Div, Paged, fitted};

use super::parts::{Listed, Press, Row, column, pressed, refused, verbs};
use super::{COLUMN, Look};
use crate::{Feeds, words};

/// The most of its page's height that a thing takes from what is said of it.
const ABOVE: f32 = 0.5;
/// The most room the picture of its page takes in a card.
const PICTURE: (f32, f32) = (360., 240.);

/// What is known of the thing slides by itself, over the talk, which does too.
pub(super) fn page(view: &Feeds, thing: &Thing, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let known = div()
        .id("thing-known")
        .flex_none()
        .w_full()
        .overflow_y_scroll()
        .child(known(view, thing, look, cx));
    let known = fitted(known, |size, style| style.max_h(size.height * ABOVE));
    let talk = view.talk_link(&thing.talk).map(|link| {
        view::embed("thing-talk", link)
            .body()
            .given(frame::encode(&Given::default()))
            .w_full()
            .flex_1()
            .min_h_0()
    });
    div()
        .size_full()
        .flex()
        .flex_col()
        .mx_auto()
        .when(!look.ladder.touch, |page| page.max_w(COLUMN))
        .child(known)
        .children(talk)
        .into_any_element()
}

fn known(view: &Feeds, thing: &Thing, look: Look, cx: &mut Context<Feeds>) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let (of, who) = (thing.clone(), view.named(thing.by));
    let brought = cx.timed(move |now| words::brought_in(&of, &who, now));
    let named = words::open_at(&thing.site);
    let opens = design::open_button("thing-open", named, thing.opens.clone(), ladder, theme);
    let named = say!(look_again);
    let address = thing.opens.clone();
    let again = pressed(cx, move |view, cx| {
        view.look_at_a_thing_again(address.clone(), cx)
    });
    let again = design::button("thing-again", named, ladder, theme, again)
        .kind(Kind::Quiet)
        .busy(view.is_busy());
    let may_ask_again = view.account.is_some() && words::is_read_where_it_is(thing);
    let does = verbs(look)
        .child(opens.kind(Kind::Outline))
        .children(may_ask_again.then_some(again));
    let page = thing.shown.as_ref().and_then(|shown| shown.page.read());
    let about = page.and_then(|page| page.about);
    column(look)
        .child(design::heading(
            "thing-title",
            thing.title.clone(),
            1,
            theme,
        ))
        .child(design::quiet(brought.unwrap_or_default(), theme))
        .children(stands(view, thing, look, cx))
        .children(about.map(|about| div().line_clamp(3).child(about)))
        .child(does)
        .children(refused(view, look))
        .child(linked(view, look, cx))
}

/// How it stands and in whose word, and what keeps its service from saying so.
fn stands(view: &Feeds, thing: &Thing, look: Look, cx: &mut Context<Feeds>) -> Option<Div> {
    let of = thing.clone();
    let who = thing.called.as_ref().and_then(|called| called.by);
    let who = who.map(|who| view.named(who)).unwrap_or_default();
    let lines = cx.timed(move |now| words::of_a_thing(&of, &who, now));
    let lines = lines.filter(|lines| !lines.is_empty())?;
    let lines = lines.into_iter().map(|line| {
        let ink = super::parts::ink(&line, look.theme);
        design::quiet(line.said, look.theme).text_color(ink)
    });
    let lines = div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(lines);
    Some(lines)
}

/// The picture its page has for itself.
pub(super) fn pictured(picture: &Picture, theme: &Theme) -> Div {
    let surface = theme.surface;
    let drawn = blob_img(vec![blob_get_id(&picture.blob)])
        .with_loading(move || div().size_full().bg(surface).into_any_element());
    in_its_shape(drawn, fit((picture.width, picture.height), PICTURE))
}

/// The places here that link it, each leading to the newest spot that does.
pub(super) fn linked(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> Div {
    let list = Listed {
        id: "thing-linked-rows",
        more: "thing-linked-more",
        named: say!(where_it_is_linked),
        none: say!(nothing_links_it_now),
        held: |view| view.open.linked.as_mut(),
        stands: |view| &mut view.open.stand,
        leads: |_| false,
        is_on_a_page: true,
    };
    let row = |linked: &LinkedAt, cx: &mut Context<Feeds>| place(view, linked, cx);
    let rows = list.drawn(view.open.linked.as_ref(), &view.open.stand, row, look, cx);
    let named = say!(where_it_is_linked);
    let head = design::section_head("thing-linked", named, look.ladder, look.theme);
    div().flex().flex_col().child(head.px_0()).child(rows)
}

fn place(view: &Feeds, linked: &LinkedAt, cx: &mut Context<Feeds>) -> Row {
    let link = view.link_here(&linked.at);
    let glance = view.glance_at(linked).map(str::to_owned);
    let (of, who) = (linked.clone(), view.named(linked.by));
    let by = cx.timed(move |now| words::linked_by(&of, &who, now));
    let said = glance.unwrap_or_else(|| by.unwrap_or_default());
    let opened = link.clone();
    let press: Press = Box::new(move |_, _, cx| {
        if let Some(link) = &opened {
            cx.host().open_link(link);
        }
    });
    Row {
        id: format!("linked-{}", linked.place),
        title: linked.title.clone(),
        about: words::quiet(said),
        is_open: false,
        address: link,
        press,
    }
}

/// Whether the places that link it are read, for a card that is to open once.
pub(crate) fn is_linked_read(linked: Option<&Paged<LinkedAt, Feeds>>) -> bool {
    linked.is_some_and(|linked| !linked.is_loading())
}
