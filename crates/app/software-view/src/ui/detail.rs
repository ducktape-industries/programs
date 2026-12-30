//! The picked app's pane: the one act it takes under its name, which on a page of its own the head
//! says, what the network has yet to allow it, what it is, its part on a node, and its code behind a
//! closed row.
use view::design::{Kind, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::list::word;
use super::unread::Part;
use super::words::state;
use super::{On, adding, codes, group, heading, released, undo, unread, update, vote, went};
use crate::pack::{Checked, Stands};
use crate::{Busy, Place, Software, old_page};

pub fn checked<'a>(on: On<'a>, app: &str) -> Option<&'a Checked> {
    on.view.checked_for(&Place::App(app.to_owned()))
}

fn waits(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let On { ladder, theme, .. } = on;
    let row = on.view.unvoted(app).filter(|row| row.lacks_a_need())?;
    let lead = say!(code_this_one_runs_now_asks);
    let asks = row.asks().into_iter();
    let waits = group()
        .child(heading(
            "apps-head-not-allowed",
            say!(not_allowed_on_node_yet),
            on,
        ))
        .child(design::quiet(lead, theme))
        .children(asks.map(|words| hosting_view::asked(words, ladder)));
    if let Some(why) = row.unnamed() {
        return Some(waits.child(design::quiet(why, theme)));
    }
    let pack = &on.shelf.pack;
    if let Some(vote) = pack.vote_allowing(row) {
        return Some(waits.child(vote::open(on, say!(in_vote), vote, pack.needed)));
    }
    let start = vote::start(
        on,
        ("apps-allow", say!(start_vote_to_allow_it)),
        Kind::Primary,
        Busy::Allowing,
        Software::allow,
        cx,
    );
    let waits = waits
        .child(design::quiet(say!(this_does_not_work_until), theme))
        .children(asks_the_reader(on, app))
        .child(start)
        .children(went(on, &[Busy::Allowing]));
    Some(waits)
}

/// That the vote's press asks the reader too, whose own computer runs the app with no yes to that yet.
fn asks_the_reader(on: On, app: &str) -> Option<Div> {
    let hosted = on.view.hosted(app);
    let mut mine = hosted.into_iter().flat_map(|hosted| &hosted.mine);
    let is_asked = mine.any(|node| node.slot.is_some() && !node.refuses.is_empty());
    is_asked.then(|| design::quiet(say!(it_runs_on_your_computer_so), on.theme))
}

/// What the vote has yet to say of an app that works without that word: what it could do on a computer
/// beside its work, and whether it works for each computer's owner.
fn undecided(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let row = on.view.unvoted(app).filter(|row| !row.lacks_a_need())?;
    let is_for_owners = row.undecided.is_some();
    let for_owners = is_for_owners.then_some(say!(it_works_on_computer_once));
    let undecided = group()
        .child(heading(
            "apps-head-by-itself",
            say!(on_peoples_computers),
            on,
        ))
        .children(for_owners.map(|words| design::quiet(words, on.theme)))
        .children((row.offers()).map(|words| hosting_view::asked(words, on.ladder)));
    if let Some(why) = row.unnamed() {
        return Some(undecided.child(design::quiet(why, on.theme)));
    }
    let pack = &on.shelf.pack;
    if let Some(vote) = pack.vote_allowing(row) {
        return Some(undecided.child(vote::open(on, say!(in_vote), vote, pack.needed)));
    }
    let start = vote::start(
        on,
        ("apps-by-itself", say!(start_vote_for_this)),
        Kind::Outline,
        Busy::Allowing,
        Software::allow,
        cx,
    );
    let undecided = undecided.children(asks_the_reader(on, app)).child(start);
    Some(undecided.children(went(on, &[Busy::Allowing])))
}

fn on_a_node(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let view = on.view;
    let is_running = on.shelf.runs(app);
    if let Some(Err(why)) = view.shown(app) {
        let part = Part {
            name: "apps-node",
            words: why.clone(),
            is_read_again: view.picked.is_tried(),
            reads_again: Software::reread_picked,
        };
        let line = is_running.then(|| unread::again(on, part, cx));
        return line.map(|line| design::section(on.theme).child(line));
    }
    let hosted = view.hosted(app)?;
    let is_waiting = view.unvoted(app).is_some_and(|row| row.lacks_a_need());
    let is_all_asked_above = is_running && !hosted.allowed && is_waiting;
    if is_all_asked_above {
        return None;
    }
    let shown = hosting_view::Shown {
        title: on.shelf.title(app),
        running: is_running,
        busy: view.busy.is_some(),
        pressed: view.hosting(app),
        problem: view.said(&[Busy::Hosting]).first().map(String::as_str),
        here: view.here.ready().and_then(hosting_view::Door::halo),
    };
    Some(hosting_view::section(
        hosted,
        &shown,
        on.ladder,
        on.theme,
        cx,
        Software::press,
    ))
}

fn settled(on: On, app: &str) -> Option<Div> {
    let shelf = on.shelf;
    if shelf.pack.was_undone(app).is_some() {
        return undo::was_undone(on, app);
    }
    if shelf.pack.stands(app) != Stands::Same {
        return None;
    }
    let words = match &shelf.channels {
        None => say!(up_to_date_with_what).to_owned(),
        Some(_) => {
            let release = shelf.release(&shelf.pack.runs.get(app)?.code)?;
            let sender = shelf.sender(release.link, &release.channel)?;
            say!(up_to_date_with_what_sender, sender)
        }
    };
    Some(design::quiet(words, on.theme))
}

fn otherwise_named(on: On, app: &str) -> Option<Div> {
    let in_the_pack = on.shelf.pack.names_in_the_pack.get(app)?;
    let is_the_packs = on.shelf.channels.is_none();
    let words = say!(this_network_runs_it_as, app, in_the_pack);
    is_the_packs.then(|| design::quiet(words, on.theme))
}

fn groups(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
    let update_asks = checked(on, app).and_then(|checked| on.shelf.pack.asks_with(checked));
    let is_asked_there = update_asks.is_some_and(|asks| asks.contains_key(app));
    let mut groups = released::groups(on, app, cx);
    groups.extend(update::did_not_change(on, app));
    groups.extend(update::groups(on, app, cx));
    groups.extend(adding::groups(on, app, cx));
    groups.extend(otherwise_named(on, app));
    if !is_asked_there {
        groups.extend(waits(on, app, cx));
    }
    if groups.is_empty() {
        groups.extend(settled(on, app));
    }
    if !is_asked_there {
        groups.extend(undecided(on, app, cx));
    }
    groups
}

/// What the app's own read tells, under all that is known without it: in the room that says it is
/// being read, and all at once, so nothing a reader is at moves.
fn read(on: On, app: &str, cx: &mut Context<Software>) -> Vec<Div> {
    let is_unread = on.shelf.runs(app) && on.view.is_reading(app);
    if is_unread {
        let reading = unread::reading("apps-node", on);
        return vec![div().p(design::space::BLOCK).child(reading)];
    }
    let last = undo::last_update(on, app, cx);
    let last = last.map(|last| design::section(on.theme).child(last));
    let on_a_node = on_a_node(on, app, cx);
    let code = codes::section(on, app, cx);
    [last, on_a_node, code].into_iter().flatten().collect()
}

/// The first line of a pane: what it is about, and how that stands.
pub fn head(
    on: On,
    by: Named,
    title: String,
    stands: impl Into<Option<(String, Tone)>>,
    caption: Option<String>,
) -> Div {
    let On { ladder, theme, .. } = on;
    let stands: Option<(String, Tone)> = stands.into();
    let stands = stands.map(|(state, tone)| word(on, "app-detail-state", state, tone));
    if matches!(by, Named::ByTheHead) {
        return div().flex().children(stands);
    }
    design::status_line(
        design::row_title(title, ladder, theme)
            .id("apps-detail-title")
            .role(Role::Heading)
            .aria_level(2)
            .font_weight(FontWeight::MEDIUM),
        stands.map(|stands| stands.into_any_element()),
        None,
        caption.map(SharedString::from),
        ladder,
        theme,
    )
}

/// The body of a pane, which scrolls by itself.
pub fn scrolls(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
}

/// Who names what the pane is about: the head of a page of its own, or the pane beside the shelf.
#[derive(Clone, Copy)]
pub enum Named {
    ByTheHead,
    ByThePane,
}

pub fn pane(on: On, app: &str, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let On {
        shelf,
        ladder,
        theme,
        ..
    } = on;
    let (state, tone) = state(on, app);
    let title = shelf.title(app).to_owned();
    let caption = Some(app.to_owned()).filter(|app| *app != title);
    let line = head(on, by, title, (state.to_owned(), tone), caption);
    let mut groups = groups(on, app, cx).into_iter();
    let top = design::section(theme).child(line).children(groups.next());
    let offer = shelf.pack.offer(app).filter(|offer| !old_page::is(offer));
    let about = offer.map(|offer| {
        let words = div().text_type(ladder.secondary);
        design::section(theme)
            .child(heading("apps-head-about", say!(about), on))
            .child(words.child(offer.summary.clone()))
    });
    scrolls("apps-detail")
        .child(top)
        .children(groups.map(|group| design::section(theme).child(group)))
        .children(about)
        .children(read(on, app, cx))
}
