//! The closed row at the end of an app's pane, for a reader who checks code: the codes, where the new
//! one comes from, the block a change lands at, and why release did not put one on by itself.
use view::Div;
use view::prelude::*;

use super::detail::checked;
use super::{On, strong};
use crate::adding::with_needs;
use crate::channel::{Stands, Update};
use crate::{Software, old_page};

fn why_held(update: &Update) -> Option<String> {
    match &update.stands {
        Stands::Review(why) => Some(why.clone()),
        _ => None,
    }
}

fn why_for_good(on: On, app: &str) -> Option<String> {
    let shown = on.view.shown(app)?.as_ref().ok()?;
    let undo = shown.undo.as_ref();
    let last = undo.and_then(|undo| undo.no_way_back.as_ref());
    shown.for_good.as_ref().or(last)?.shows()
}

fn rows(on: On, app: &str, cx: &Context<Software>) -> Vec<Div> {
    let On {
        view,
        shelf,
        ladder,
        theme,
        ..
    } = on;
    if app == old_page::ID {
        return Vec::new();
    }
    let pack = &shelf.pack;
    let said = |label: &'static str, words: String| design::fact(label, words, ladder, theme);
    let codes = |label: String, id: &str| {
        let name = format!("apps-code-{label}-{id}");
        let code = design::value_to_copy(name, label.clone(), id, ladder, theme)
            .mono()
            .copies(&view.answers, |view: &mut Software| &mut view.answers, cx);
        design::fact(label, code, ladder, theme)
    };
    let block = |at: u64| said("Block", design::grouped(at));
    let live = pack.runs.get(app).filter(|runs| !runs.code.is_empty());
    let mut rows = Vec::new();
    rows.extend(live.map(|runs| codes("Live code".to_owned(), &runs.code)));
    if let Some(update) = shelf.released(app).filter(|update| !update.is_here) {
        rows.push(codes("New code".to_owned(), &update.code));
    }
    let offer = pack.offer(app);
    let goes_back = pack.goes_back(app);
    let before = pack.may_go_back(app).filter(|_| !goes_back);
    rows.extend(before.map(|before| codes("Code before".to_owned(), &before.code)));
    if let Some(offer) = offer.filter(|_| shelf.packed(app).is_some()) {
        let label = match goes_back {
            true => "Goes back to",
            false => "New code",
        };
        rows.push(codes(label.to_owned(), &offer.code));
        let is_the_packs = !pack.is_brought(app);
        rows.extend(is_the_packs.then(|| said("From", "This node's pack".to_owned())));
        let is_program = !offer.view;
        rows.extend(is_program.then(|| said("Settings", "kept as they are".to_owned())));
    }
    rows.extend(
        shelf
            .released(app)
            .and_then(why_held)
            .map(|why| said("Why held", why)),
    );
    let unfit = checked(on, app).and_then(|checked| checked.unfit.get(app));
    let shown = unfit.into_iter().flatten().filter_map(|why| {
        let shows = why.shows.clone()?;
        Some(said("Why not", format!("{} {shows}", why.says)))
    });
    rows.extend(shown);
    let why = why_for_good(on, app);
    rows.extend(why.map(|why| said("Why it cannot be undone", why)));
    if !shelf.runs(app) {
        let adds = with_needs(pack, app).into_iter();
        rows.extend(adds.map(|add| match add.id == app {
            true => codes("New code".to_owned(), &add.code),
            false => codes(add.title.clone(), &add.code),
        }));
    }
    rows.extend(pack.coming(app).map(|coming| block(coming.at)));
    rows
}

pub fn section(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let rows = rows(on, app, cx);
    if rows.is_empty() {
        return None;
    }
    let is_open = on.view.code_is_open;
    let pressed = cx.listener(|view: &mut Software, _: &ClickEvent, _, cx| view.toggle_code(cx));
    let head = div()
        .id("apps-code")
        .flex()
        .items_center()
        .justify_between()
        .min_h(on.ladder.hit)
        .cursor_pointer()
        .role(Role::Button)
        .aria_label("Code")
        .aria_expanded(is_open)
        .focusable()
        .on_click(pressed)
        .map(|head| design::pressed_row(head, on.ladder))
        .child(strong("Code", on))
        .child(design::fold_mark(is_open, on.ladder.icon_row).text_color(on.theme.faint));
    let rows = is_open.then(|| div().flex().flex_col().children(rows));
    let rows = design::unfolded("apps-code-held", rows);
    Some(design::section(on.theme).child(head).child(rows))
}
