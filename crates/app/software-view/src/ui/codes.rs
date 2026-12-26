//! The closed row at the end of an app's pane, for a reader who checks code: the codes, whose release
//! each is and its checksum, where the new one comes from, the block a change lands at, why release
//! did not put one on by itself, and a checksum the reader was given compared with the codes.
use release_contract::Checksum;
use view::prelude::*;
use view::{Div, Stateful, Textarea, design::fonts};

use super::detail::checked;
use super::{On, danger, group, strong};
use crate::adding::with_needs;
use crate::channel::{Stands, Update};
use crate::{Software, old_page};

const GIVEN: &str = "Check a checksum you were given";
const TAKE_IT_FROM: &str =
    "Take it from the network that released the app, never from whoever gave you the file.";
const NOT_WHOLE: &str = "This is not a whole checksum. Copy all of its lines.";
const OF_ANOTHER_FILE: &str = "This checksum is of another file, not of the code here.";
const CHANGED: &str =
    "This text was changed after it was issued: the checksum is not of the lines under it.";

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

fn built_from(source: &str, id: String, on: On) -> Stateful<Div> {
    design::link(id, source.to_owned(), source, on.ladder, on.theme)
        .font_family(fonts::FAMILY_MONO)
        .whitespace_normal()
}

fn sum(id: &str, checksum: &Checksum, on: On, cx: &Context<Software>) -> Div {
    let (control, text) = (format!("apps-copy-{id}"), checksum.text());
    design::value_to_copy(control, "checksum", text, on.ladder, on.theme)
        .shown(abi::hex(&checksum.sum))
        .mono()
        .copies(
            &on.view.answers,
            |view: &mut Software| &mut view.answers,
            cx,
        )
}

fn came_with(on: On, app: &str, id: &str, cx: &Context<Software>) -> Vec<Div> {
    let Some(checksum) = on.view.checksums(app).and_then(|came| came.get(id)) else {
        return Vec::new();
    };
    let (ladder, theme) = (on.ladder, on.theme);
    let network = checksum.network.clone();
    let source = checksum.source.as_ref();
    let source = source.map(|source| built_from(source, format!("apps-source-{id}"), on));
    let validators = design::grouped(checksum.validators.len() as u64);
    let validators = format!("{validators} when it was released");
    let mut rows = vec![design::fact("Released by", network, ladder, theme)];
    rows.extend(source.map(|source| design::fact("Built from", source, ladder, theme)));
    rows.push(design::fact("Validators", validators, ladder, theme));
    let sum = sum(id, checksum, on, cx);
    rows.push(design::fact("Checksum", sum, ladder, theme));
    rows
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
    if let Some(runs) = live {
        rows.push(codes("Live code".to_owned(), &runs.code));
        rows.extend(came_with(on, app, &runs.code, cx));
    }
    if let Some(update) = shelf.released(app).filter(|update| !update.is_here) {
        rows.push(codes("New code".to_owned(), &update.code));
        rows.extend(came_with(on, app, &update.code, cx));
    }
    let offer = pack.offer(app);
    let goes_back = pack.goes_back(app);
    if let Some(before) = pack.may_go_back(app).filter(|_| !goes_back) {
        rows.push(codes("Code before".to_owned(), &before.code));
        rows.extend(came_with(on, app, &before.code, cx));
    }
    if let Some(offer) = offer.filter(|_| shelf.packed(app).is_some()) {
        let label = match goes_back {
            true => "Goes back to",
            false => "New code",
        };
        rows.push(codes(label.to_owned(), &offer.code));
        rows.extend(came_with(on, app, &offer.code, cx));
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

fn is_of(on: On, app: &str, checksum: &Checksum) -> Option<&'static str> {
    let has = |id: &str| schedule_view::code_of(id).is_some_and(|id| checksum.files.contains(&id));
    let mut codes = on.shelf.codes(app).into_iter();
    codes.find(|(_, code)| has(code)).map(|(which, _)| which)
}

fn announced(line: Div) -> Stateful<Div> {
    design::announced(line.id("apps-given-said"))
}

fn said_of(on: On, app: &str, given: &Checksum) -> Div {
    if given.worked_out() != given.sum {
        return div().child(announced(danger(CHANGED, on)));
    }
    let Some(which) = is_of(on, app, given) else {
        return div().child(announced(danger(OF_ANOTHER_FILE, on)));
    };
    let words = format!("This is the {which}, as {} released it.", given.network);
    let words = div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.success)
        .child(words);
    let source = given.source.as_ref();
    let source = source.map(|source| built_from(source, "apps-source-given".to_owned(), on));
    let source = source.map(|source| design::fact("Built from", source, on.ladder, on.theme));
    group().child(announced(words)).children(source)
}

fn given(on: On, app: &str) -> Option<Div> {
    on.view.checksums(app)?;
    let text = on.view.given.text();
    let read = (!text.trim().is_empty()).then(|| Checksum::read(&text));
    let input = Textarea::new("apps-given", &on.view.given, GIVEN)
        .placeholder("Paste it here")
        .autocorrect(false)
        .suggestions(false)
        .w_full()
        .min_h(on.ladder.control);
    let field = design::field(input, on.ladder, on.theme)
        .mono()
        .label(GIVEN);
    let field = match &read {
        Some(Err(_)) => field.problem(NOT_WHOLE),
        Some(Ok(_)) | None => field.caption(TAKE_IT_FROM),
    };
    let said = read.and_then(Result::ok);
    let said = said.map(|checksum| said_of(on, app, &checksum));
    Some(group().py(design::space::MD).child(field).children(said))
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
    let given = given(on, app);
    let rows = is_open.then(|| div().flex().flex_col().children(rows).children(given));
    let rows = design::unfolded("apps-code-held", rows);
    Some(design::section(on.theme).child(head).child(rows))
}
