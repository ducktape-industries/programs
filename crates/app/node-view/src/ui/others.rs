//! Computers that are not the reader's, on screen: the rows of those that are no member either, the page
//! of one, and what a computer runs for the network, which a member's page says too.
use view::design::{Ladder, Lead};
use view::prelude::*;
use view::{Div, Stateful};

use super::{computers, list, parts};
use crate::computers::short;
use crate::hosting::{Answers, Runs};
use crate::others::Other;
use crate::queries::Listed;
use crate::{Nodes, Pick, words};

pub(super) fn row_key(key: &[u8]) -> String {
    format!("nodes-other-{}", abi::hex(key))
}

pub(super) fn rows(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    let listing = view.others.listing.as_ref();
    let is_to_come = view.reads_the_members() | view.reads_the_readers();
    let Some(listing) = listing.filter(|_| !is_to_come) else {
        return Vec::new();
    };
    let others = view.listed_nowhere_else();
    let more = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.more_others(cx));
    let further = match listing.failed() {
        Some(refusal) => {
            let why = design::sentence(refusal);
            let refused = design::refused("nodes-others-more", why, ladder, theme, more);
            Some(refused.into_any_element())
        }
        None => {
            let named = ("nodes-others-more", say!(other_computers_in_text));
            let more = design::show_more(listing.further(), named, ladder, theme, more);
            more.map(IntoElement::into_any_element)
        }
    };
    let has_none = others.is_empty() & further.is_none();
    if has_none {
        return Vec::new();
    }
    let is_whole = !listing.goes_on() & listing.failed().is_none();
    let count = is_whole.then(|| design::grouped(others.len() as u64));
    let head = design::section_head("nodes-others", say!(other_computers), ladder, theme);
    let mut rows = vec![head.children(count).into_any_element()];
    for other in others {
        rows.push(row(view, other, one_page, ladder, theme, cx).into_any_element());
    }
    rows.extend(further);
    rows
}

fn row(
    view: &Nodes,
    other: &Other,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let key = short(other.key());
    let name = view.called(&other.keys);
    let title = match &name {
        Some(name) => design::row_title(name.clone(), ladder, theme),
        None => design::row_title(key.clone(), ladder, theme)
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.secondary),
    };
    let which = name.as_ref().map(|_| words::key(&key));
    let whose = Some(view.whose(&other.keys)).filter(|whose| !whose.is_empty());
    let caption: Vec<String> = whose.into_iter().chain(which).collect();
    let says = caption.join(". ");
    list::row(
        row_key(other.key()),
        "server",
        title.into_any_element(),
        div().into_any_element(),
        caption.join(" · "),
        Vec::new(),
        list::picked(one_page, view.picks(|key| other.is(key))),
        Pick::Computer(other.key().to_vec()),
        (name.unwrap_or(key), says),
        ladder,
        theme,
        cx,
    )
}

pub(super) fn computer(
    view: &Nodes,
    key: &[u8],
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let page = div().id("nodes-other").flex().flex_col();
    let Some(keys) = view.keys_of(key) else {
        let refused = view.seen(key).and_then(Loadable::failed);
        if let Some(refusal) = refused {
            let why = design::sentence(refusal);
            let again = computers::moves(None, cx, Nodes::read_the_one_shown);
            let refused = design::refused("nodes-other-unread", why, ladder, theme, again);
            return page.child(refused);
        }
        let id = "nodes-other-loading";
        let comes = design::coming(id, say!(reading_this_computer), ladder, theme);
        let comes = comes.head(Lead::Icon).facts(1);
        return page.child(comes.rows(Lead::Nothing, 2).build());
    };
    if keys.is_empty() {
        let gone = design::quiet(say!(no_computer_has_this_key), theme);
        return page.child(design::section(theme).id("nodes-gone").child(gone));
    }
    let short = short(key);
    let name = view.called(&keys).unwrap_or_else(|| short.clone());
    let head = (!one_page).then(|| computers::head("nodes-other-title", name, ladder));
    let whose = (!one_page).then(|| design::quiet(view.whose(&keys), theme));
    let whole = abi::hex(key);
    let copies = design::value_to_copy("nodes-other-key", say!(its_key), whole, ladder, theme)
        .shown(short)
        .mono()
        .copies(&view.answers, |view: &mut Nodes| &mut view.answers, cx);
    let which = design::section(theme)
        .children(head)
        .children(whose)
        .child(design::fact(say!(key), copies, ladder, theme));
    page.child(which).child(runs(view, key, ladder, theme, cx))
}

pub(super) fn runs(
    view: &Nodes,
    key: &[u8],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let head = computers::head("nodes-runs-title", say!(what_it_runs), ladder);
    let section = design::section(theme).id("nodes-runs").child(head);
    let seen = match view.seen(key) {
        Some(Loadable::Ready(seen) | Loadable::Reloading(seen, _)) => seen,
        Some(Loadable::Failed(refusal)) => {
            let why = design::sentence(refusal);
            let again = computers::moves(None, cx, Nodes::read_the_one_shown);
            let refused = design::refused("nodes-runs-unread", why, ladder, theme, again);
            return section.child(refused);
        }
        Some(Loadable::Idle | Loadable::Loading(_)) | None => {
            let id = "nodes-runs-loading";
            let comes = design::coming(id, say!(reading_this_computer), ladder, theme).inset();
            return section.child(comes.rows(Lead::Nothing, 2).build());
        }
    };
    if seen.runs.is_empty() {
        return section.child(design::quiet(say!(it_runs_nothing_for_network), theme));
    }
    let keys = view.keys_of(key).unwrap_or_default();
    let programs = seen.runs.iter().enumerate().map(|(at, runs)| {
        div()
            .id(("nodes-run", at))
            .child(program(view, &keys, runs, ladder, theme))
    });
    section.child(div().flex().flex_col().children(programs))
}

fn program(
    view: &Nodes,
    keys: &[Listed],
    runs: &Runs,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let whom = runs.answers.as_ref().map(|answers| match answers {
        Answers::Everyone => words::for_anyone(&computers::network(view)),
        Answers::Named { its_owner, others } => for_whom(view, keys, others, *its_owner),
    });
    let line = computers::AppLine {
        program: &runs.program,
        title: &runs.title,
        beside: None,
        says: runs.says.iter().cloned().chain(whom).collect(),
        fails: runs.fails.as_deref().map(words::fails),
        opens: parts::link_to_app(view, &runs.program),
    };
    computers::app_line(line, ladder, theme)
}

/// `named` beside its owner, where `its_owner` too. A computer on an account of its own is nobody's.
fn for_whom(view: &Nodes, keys: &[Listed], named: &[u64], its_owner: bool) -> String {
    let is_somebody = |account: &u64| !view.is_nobodys(*account, keys);
    let owner = keys.iter().find_map(|key| key.owner);
    let for_its_owner = its_owner && owner.as_ref().is_some_and(is_somebody);
    let callers = named.iter().copied();
    let callers: Vec<u64> = callers.filter(is_somebody).collect();
    let is_for_nobody = named.is_empty() & !its_owner;
    let is_for_somebody = is_for_nobody | for_its_owner | !callers.is_empty();
    match is_for_somebody {
        true => words::for_whom(computers::called(view, &callers), for_its_owner),
        false => say!(for_the_network_itself).to_owned(),
    }
}
