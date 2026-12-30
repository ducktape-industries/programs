//! The closed row at the end of an app's pane, for a reader who checks code: the codes, whose release
//! each is and its checksum, where the new one comes from, the block a change lands at, why release
//! did not put one on by itself, and a checksum the reader was given compared with the codes.
use release_contract::Checksum;
use view::prelude::*;
use view::{Div, Stateful, Textarea, design::fonts};

use super::{On, danger, group, strong};
use crate::adding::with_needs;
use crate::channel::{Stands, Update};
use crate::{Software, old_page};

const CHANGED: Words = crate::sentences::this_text_was_changed_after;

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
    let validators = say!(validators_when_it_was_released, validators);
    let mut rows = vec![design::fact(say!(released_by), network, ladder, theme)];
    rows.extend(source.map(|source| design::fact(say!(built_from), source, ladder, theme)));
    rows.push(design::fact(say!(validators), validators, ladder, theme));
    let sum = sum(id, checksum, on, cx);
    rows.push(design::fact(say!(checksum), sum, ladder, theme));
    rows
}

fn said(on: On, label: &'static str, words: String) -> Div {
    design::fact(label, words, on.ladder, on.theme)
}

fn code(on: On, (of, label): (&str, String), id: &str, cx: &Context<Software>) -> Div {
    let name = format!("apps-code-{of}-{id}");
    let code = design::value_to_copy(name, label.clone(), id, on.ladder, on.theme)
        .mono()
        .copies(
            &on.view.answers,
            |view: &mut Software| &mut view.answers,
            cx,
        );
    design::fact(label, code, on.ladder, on.theme)
}

fn with_its_release(
    on: On,
    app: &str,
    (of, label): (&str, &str),
    id: &str,
    cx: &Context<Software>,
) -> Vec<Div> {
    let mut rows = vec![code(on, (of, label.to_owned()), id, cx)];
    rows.extend(came_with(on, app, id, cx));
    rows
}

fn together(rows: Vec<Div>) -> Option<Div> {
    (!rows.is_empty()).then(|| div().flex().flex_col().children(rows))
}

fn offered(on: On, app: &str, cx: &Context<Software>) -> Vec<Div> {
    let pack = &on.shelf.pack;
    let Some(offer) = pack.offer(app).filter(|_| on.shelf.packed(app).is_some()) else {
        return Vec::new();
    };
    let label = match pack.goes_back(app) {
        true => ("back", say!(goes_back_to)),
        false => ("new", say!(new_code_title)),
    };
    let mut rows = with_its_release(on, app, label, &offer.code, cx);
    if !pack.is_brought(app) {
        rows.push(said(on, say!(from), say!(this_nodes_pack).to_owned()));
    }
    if !offer.view {
        rows.push(said(on, say!(settings), say!(kept_as_they_are).to_owned()));
    }
    rows
}

fn added(on: On, app: &str, cx: &Context<Software>) -> Vec<Div> {
    if on.shelf.runs(app) {
        return Vec::new();
    }
    let adds = with_needs(&on.shelf.pack, app).into_iter();
    let adds = adds.map(|add| match add.id == app {
        true => code(on, ("new", say!(new_code_title).to_owned()), &add.code, cx),
        false => {
            let title = on.shelf.title(&add.id).to_owned();
            code(on, (&add.id, title), &add.code, cx)
        }
    });
    adds.collect()
}

fn reasons(on: On, app: &str) -> Vec<Div> {
    let held = on.shelf.released(app).and_then(why_held);
    let held = held.map(|why| said(on, say!(why_held), why));
    let unfit = on.view.unfit(app).into_iter().flatten();
    let unfit = unfit.filter_map(|why| {
        let shows = why.shows.clone()?;
        Some(said(on, say!(why_not), format!("{} {shows}", why.says)))
    });
    let for_good = why_for_good(on, app);
    let for_good = for_good.map(|why| said(on, say!(why_it_cannot_be_undone), why));
    let coming = on.shelf.pack.coming(app);
    let block = coming.map(|coming| said(on, say!(block), design::grouped(coming.at)));
    let reasons = held.into_iter().chain(unfit);
    reasons.chain(for_good).chain(block).collect()
}

fn groups(on: On, app: &str, cx: &Context<Software>) -> Vec<Div> {
    if app == old_page::ID {
        return Vec::new();
    }
    let pack = &on.shelf.pack;
    let of = |label: (&str, &str), id: &str| with_its_release(on, app, label, id, cx);
    let live = pack.runs.get(app).filter(|runs| !runs.code.is_empty());
    let new = on.shelf.released(app).filter(|update| !update.is_here);
    let before = pack.may_go_back(app).filter(|_| !pack.goes_back(app));
    let groups = [
        live.map_or_else(Vec::new, |runs| of(("live", say!(live_code)), &runs.code)),
        new.map_or_else(Vec::new, |update| {
            of(("new", say!(new_code_title)), &update.code)
        }),
        before.map_or_else(Vec::new, |before| {
            of(("before", say!(code_before)), &before.code)
        }),
        offered(on, app, cx),
        added(on, app, cx),
        reasons(on, app),
    ];
    groups.into_iter().filter_map(together).collect()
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
        return div().child(announced(danger(say!(this_checksum_is_of_another), on)));
    };
    let words = say!(this_is_which_as_network, which, network = given.network);
    let words = div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.success)
        .child(words);
    let source = given.source.as_ref();
    let source = source.map(|source| built_from(source, "apps-source-given".to_owned(), on));
    let source = source.map(|source| design::fact(say!(built_from), source, on.ladder, on.theme));
    group().child(announced(words)).children(source)
}

fn given(on: On, app: &str) -> Option<Div> {
    on.view.checksums(app)?;
    let text = on.view.given.text();
    let read = (!text.trim().is_empty()).then(|| Checksum::read(&text));
    let input = Textarea::new(
        "apps-given",
        &on.view.given,
        say!(check_checksum_you_were_given),
    )
    .placeholder(say!(paste_it_here))
    .autocorrect(false)
    .suggestions(false)
    .w_full()
    .min_h(on.ladder.control);
    let field = design::field(input, on.ladder, on.theme)
        .mono()
        .label(say!(check_checksum_you_were_given));
    let field = match &read {
        Some(Err(_)) => field.problem(say!(this_is_not_whole_checksum)),
        Some(Ok(_)) | None => field.caption(say!(take_it_from_network_that)),
    };
    let said = read.and_then(Result::ok);
    let said = said.map(|checksum| said_of(on, app, &checksum));
    Some(group().pb(design::space::MD).child(field).children(said))
}

pub fn section(on: On, app: &str, cx: &mut Context<Software>) -> Option<Div> {
    let groups = groups(on, app, cx);
    if groups.is_empty() {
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
        .role(Role::Button)
        .aria_label(say!(code))
        .aria_expanded(is_open)
        .focusable()
        .on_click(pressed)
        .map(|head| design::pressed_row(head, on.ladder))
        .child(strong(say!(code), on))
        .child(design::fold_mark(is_open, on.ladder.icon_row).text_color(on.theme.faint));
    let given = given(on, app);
    let held = is_open.then(|| {
        let held = div().flex().flex_col().gap(design::space::LG);
        held.children(groups).children(given)
    });
    let held = design::unfolded("apps-code-held", held);
    Some(design::section(on.theme).child(head).child(held))
}
