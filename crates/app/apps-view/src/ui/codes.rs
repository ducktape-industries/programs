//! The closed row at the end of an app's pane, for a reader who checks code: the codes, where the new
//! one comes from, the block a change lands at, and why release did not put one on by itself.
use view::Div;
use view::prelude::*;

use super::{On, strong};
use crate::adding::with_needs;
use crate::channel::{Stands, Update};
use crate::{Apps, old_page};

fn why_held(update: &Update) -> Option<String> {
    match &update.stands {
        Stands::Review(why) => Some(why.clone()),
        _ => None,
    }
}

fn rows(on: On, app: &str, cx: &Context<Apps>) -> Vec<Div> {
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
            .copies(&view.answers, |view: &mut Apps| &mut view.answers, cx);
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
    if let Some(offer) = offer.filter(|_| shelf.packed(app).is_some()) {
        rows.push(codes("New code".to_owned(), &offer.code));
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
    if !shelf.runs(app) {
        let adds = with_needs(pack, app).into_iter();
        rows.extend(adds.map(|add| match add.id == app {
            true => codes("New code".to_owned(), &add.code),
            false => codes(add.title.clone(), &add.code),
        }));
    }
    rows.extend(pack.moves_at(app).map(block));
    rows
}

pub fn section(on: On, app: &str, cx: &mut Context<Apps>) -> Option<Div> {
    let rows = rows(on, app, cx);
    if rows.is_empty() {
        return None;
    }
    let is_open = on.view.code_is_open;
    let pressed = cx.listener(|view: &mut Apps, _: &ClickEvent, _, cx| view.toggle_code(cx));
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
