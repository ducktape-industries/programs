//! The picked app's pane: the one act it takes under its name, which on a page of its own the head
//! says, what the network has yet to allow it, what it is, its part on a node, and its code behind a
//! closed row.
use computers_view::{asked, if_allowed, unnamed, writes_to};
use halo_role::asks_to;
use view::design::{Kind, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::list::word;
use super::unread::Part;
use super::words::state;
use super::{
    On, adding, at_the_computers, codes, group, heading, released, undo, unread, update, vote, went,
};
use crate::pack::{Checked, Stands};
use crate::{Busy, Place, Software, old_page};

pub fn checked<'a>(on: On<'a>, app: &str) -> Option<&'a Checked> {
    on.view.checked_for(&Place::App(app.to_owned()))
}

pub fn waits(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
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
        .children(asks.map(|words| asked(words, ladder)));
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
    let part = on.view.on_a_computer(app);
    let is_asked = part.is_some_and(|part| part.asks_the_reader);
    is_asked.then(|| design::quiet(say!(it_runs_on_your_computer_so), on.theme))
}

/// What an app could do on a computer beside its work, once the vote says so.
pub fn offers(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let row = on.view.unvoted(app).filter(|row| !row.lacks_a_need())?;
    let offers = group()
        .child(heading(
            "apps-head-by-itself",
            say!(on_peoples_computers),
            on,
        ))
        .children((row.offers()).map(|words| asked(words, on.ladder)));
    if let Some(why) = row.unnamed() {
        return Some(offers.child(design::quiet(why, on.theme)));
    }
    let pack = &on.shelf.pack;
    if let Some(vote) = pack.vote_allowing(row) {
        return Some(offers.child(vote::open(on, say!(in_vote), vote, pack.needed)));
    }
    let start = vote::start(
        on,
        ("apps-by-itself", say!(start_vote_for_this)),
        Kind::Outline,
        Busy::Allowing,
        Software::allow,
        cx,
    );
    let offers = offers.children(asks_the_reader(on, app)).child(start);
    Some(offers.children(went(on, &[Busy::Allowing])))
}

/// The part of the app that runs on a computer: what it asks to do there, and the way to where whoever
/// has one chooses whether theirs runs it.
pub fn on_a_node(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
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
    let part = &view.on_a_computer(app)?.states;
    let waits = view.unvoted(app).filter(|row| row.lacks_a_need());
    let is_all_asked_above = is_running && waits.is_some_and(|row| row.stands.is_none());
    if is_all_asked_above {
        return None;
    }
    let grants = part.grants.iter().map(|grant| asks_to(*grant).to_owned());
    let targets = part.targets.iter().map(|target| writes_to(target));
    let optional = part.optional.iter().map(|grant| if_allowed(*grant));
    let asks = grants.chain(targets).chain(optional);
    let section = design::section(on.theme)
        .child(heading("apps-head-on-a-node", say!(on_node), on))
        .child(design::quiet(say!(part_of_this_app_runs), on.theme))
        .children(asks.map(|words| asked(words, on.ladder)));
    if is_running {
        let chooses = at_the_computers(on, app).map(|link| {
            let id = "apps-on-a-node";
            let label = say!(choose_where_it_runs);
            div()
                .flex()
                .child(design::open_button(id, label, link, on.ladder, on.theme))
        });
        return Some(section.children(chooses));
    }
    let never_runs = unnamed(&part.grants).or_else(|| unnamed(&part.optional));
    let later = match never_runs {
        Some(why) => why.to_owned(),
        None => say!(once_title_runs_here_you, title = on.shelf.title(app)),
    };
    Some(section.child(design::quiet(later, on.theme)))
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
        groups.extend(offers(on, app, cx));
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
        super::full_title(on, title)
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

/// The first line of an app's pane.
pub fn line(on: On, app: &str, by: Named) -> Div {
    let (state, tone) = state(on, app);
    let title = on.shelf.pack.words(app).name.to_owned();
    let caption = Some(app.to_owned()).filter(|app| *app != title);
    head(on, by, title, (state.to_owned(), tone), caption)
}

/// What an app says that it is.
pub fn about(on: On, app: &str) -> Option<Div> {
    let pack = &on.shelf.pack;
    let summary = pack.words(app).summary;
    let is_old = pack.offer(app).is_some_and(old_page::is);
    let says_more = !is_old && !summary.is_empty();
    says_more.then(|| {
        let text = div().text_type(on.ladder.secondary);
        design::section(on.theme)
            .child(heading("apps-head-about", say!(about), on))
            .child(text.child(summary.to_owned()))
    })
}

pub fn pane(on: On, app: &str, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let theme = on.theme;
    let mut groups = groups(on, app, cx).into_iter();
    let top = design::section(theme).child(line(on, app, by));
    scrolls("apps-detail")
        .child(top.children(groups.next()))
        .children(groups.map(|group| design::section(theme).child(group)))
        .children(about(on, app))
        .children(read(on, app, cx))
}
