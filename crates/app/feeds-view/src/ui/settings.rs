//! What is changed of a feed that is followed: its name, how often it is read, the rooms it tells,
//! its address, and that it is followed no more.
use feeds_contract::{Feed, Source};
use view::design::{self, Kind};
use view::prelude::*;

use super::parts::{column, head, pressed, refused, title, verbs};
use super::picker::{Shown, line};
use super::{Look, check, parts};
use crate::open::Changing;
use crate::pick::What;
use crate::{Feeds, words};

const NAME: &str = "feed-name";
const ADDRESS: &str = "feed-another-address";

pub(super) fn page(view: &Feeds, feed: &Feed, look: Look, cx: &mut Context<Feeds>) -> AnyElement {
    let Some(changing) = &view.open.changing else {
        return parts::page_to_come(look);
    };
    if view.account.is_none() {
        let (title, hint) = (
            say!(create_an_account_to_follow),
            say!(what_is_followed_here_says),
        );
        return super::empty("feeds-signed-out", title, hint, look);
    }
    let up = pressed(cx, |view, cx| view.step_back(cx));
    let up = (!look.alone).then(|| {
        let name = feed.name.clone();
        design::back_to("settings-back", name, look.ladder, look.theme, up)
    });
    let is_read = matches!(feed.source, Source::Read(_));
    let reads = is_read.then(|| check::reads(view, look, cx));
    let address = is_read.then(|| address(view, changing, look, cx));
    column(look)
        .children(up)
        .children(title("settings-title", say!(settings), look))
        .children(refused(view, look))
        .child(name(view, feed, changing, look, cx))
        .children(reads)
        .children(tells(view, look, cx))
        .children(address)
        .child(stop(view, look, cx))
        .into_any_element()
}

fn name(
    view: &Feeds,
    feed: &Feed,
    changing: &Changing,
    look: Look,
    cx: &mut Context<Feeds>,
) -> impl IntoElement + use<> {
    let typed = changing.name.text();
    let typed = typed.trim();
    let is_another = !typed.is_empty() & (typed != feed.name);
    let submit = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.rename(cx));
    let name = Input::new(NAME, &changing.name, say!(name))
        .required(true)
        .on_submit(submit);
    let name = design::field(name, look.ladder, look.theme).label(say!(name));
    let save = pressed(cx, |view, cx| view.rename(cx));
    let save = design::button("feed-rename", say!(save), look.ladder, look.theme, save)
        .kind(Kind::Outline)
        .busy(view.is_busy());
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(name)
        .when(is_another, |form| form.child(verbs(look).child(save)))
}

fn tells(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> Option<impl IntoElement + use<>> {
    let rooms = view.open.tells.ready().filter(|_| view.chat.runs())?;
    let mut told = Vec::new();
    for room in rooms {
        let id = room.id.clone();
        let stop = pressed(cx, move |view, cx| view.tell(id.clone(), false, cx));
        let stop = design::button(
            SharedString::from(format!("feed-untell-{}", room.id)),
            say!(stop),
            look.ladder,
            look.theme,
            stop,
        )
        .kind(Kind::Quiet)
        .small()
        .named(words::stop_telling(&room.name))
        .enabled(!view.is_busy());
        let named = div().flex_1().min_w_0().truncate();
        told.push(
            div()
                .min_h(look.ladder.row)
                .flex()
                .items_center()
                .gap(design::space::SM)
                .border_b_1()
                .border_color(look.theme.border)
                .child(named.child(format!("#{}", room.name)))
                .child(stop),
        );
    }
    let nothing = Shown::Nothing(say!(tell_room));
    let another = line(view, What::Tells, say!(tells), (nothing, 0), look, cx);
    let column = div().flex().flex_col();
    Some(column.child(another).children(told))
}

fn address(
    view: &Feeds,
    changing: &Changing,
    look: Look,
    cx: &mut Context<Feeds>,
) -> impl IntoElement + use<> {
    let held = view.open.address().map(|held| held.address.as_str());
    let typed = changing.address.text();
    let typed = typed.trim();
    let is_another = !typed.is_empty() & (Some(typed) != held);
    let submit = cx.listener(|view: &mut Feeds, _: &(), _, cx| view.change_address(cx));
    let address = Input::new(ADDRESS, &changing.address, say!(address))
        .required(true)
        .on_submit(submit);
    let address = design::field(address, look.ladder, look.theme).label(say!(address));
    let read = pressed(cx, |view, cx| view.change_address(cx));
    let read = design::button(
        "feed-reads-it",
        say!(read_it),
        look.ladder,
        look.theme,
        read,
    )
    .kind(Kind::Outline)
    .busy(view.is_busy());
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::SM)
        .child(address)
        .when(is_another, |form| form.child(verbs(look).child(read)))
}

/// What came of a feed goes with it, so it is asked twice.
fn stop(view: &Feeds, look: Look, cx: &mut Context<Feeds>) -> impl IntoElement + use<> {
    let (ladder, theme) = (look.ladder, look.theme);
    let part = div().flex().flex_col().gap(design::space::XS);
    let part = part.child(head("feed-stop-head", say!(stop_following), look));
    let part = part.child(design::quiet(say!(what_came_of_it_goes), theme));
    if !view.open.is_leaving {
        let ask = pressed(cx, |view, cx| view.asks_to_leave(true, cx));
        let ask = design::button("feed-stop", say!(stop_following), ladder, theme, ask);
        return part.child(verbs(look).child(ask.kind(Kind::Outline)));
    }
    let stop = pressed(cx, |view, cx| view.unfollow(cx));
    let stop = design::button("feed-stop-yes", say!(stop_following), ladder, theme, stop)
        .kind(Kind::Danger)
        .busy(view.is_busy());
    let keep = pressed(cx, |view, cx| view.asks_to_leave(false, cx));
    let keep = design::button("feed-stop-no", say!(keep_following), ladder, theme, keep);
    part.child(verbs(look).child(stop).child(keep.kind(Kind::Quiet)))
}
