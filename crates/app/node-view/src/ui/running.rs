//! The page of one program on screen (`running.rs`): what it asks for on a computer, which ones run it, and its switch on
//! each of the reader's; else why there is none.
use computers_view::{asked, if_allowed, writes_to};
use halo_contract::asks_to;
use view::design::{Ladder, Lead};
use view::prelude::*;
use view::{Div, Stateful};

use super::{computers, parts};
use crate::computers::{Read, short};
use crate::running::{Part, Runs};
use crate::{Nodes, words};

const NAMED: usize = 3;

pub(super) fn title(view: &Nodes, program: &str) -> String {
    let runs = view.running.read.ready().and_then(Option::as_ref);
    match runs {
        Some(runs) => runs.title.clone(),
        None => design::program_name(program).to_owned(),
    }
}

pub(super) fn render(
    view: &Nodes,
    program: &str,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let page = div().id("nodes-running").flex().flex_col();
    let name = title(view, program);
    let head = (!one_page).then(|| computers::head("nodes-running-title", name.clone(), ladder));
    let page = page.children(head.map(|head| design::section(theme).child(head)));
    let runs = match &*view.running.read {
        Loadable::Ready(runs) | Loadable::Reloading(runs, _) => runs,
        Loadable::Failed(refusal) => {
            let again = computers::moves(None, cx, Nodes::read_what_runs);
            let why = design::sentence(refusal);
            return page.child(design::refused("nodes-running", why, ladder, theme, again));
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "nodes-running-loading";
            let comes = design::coming(id, say!(reading_where_it_runs), ladder, theme);
            return page.child(comes.rows(Lead::Nothing, 2).build());
        }
    };
    let nothing = |words: String| {
        let line = design::quiet(words, theme).id("nodes-running-nothing");
        design::section(theme).child(line)
    };
    let part = match runs {
        None => return page.child(nothing(say!(no_app_goes_by_this_name, name))),
        Some(Runs { part: None, .. }) => {
            return page.child(nothing(say!(app_runs_on_no_computer, name)));
        }
        Some(Runs {
            part: Some(part), ..
        }) => part,
    };
    let page = page.children(asks(part, ladder, theme));
    if !part.is_let {
        return page.child(waits(view, program, ladder, theme));
    }
    let read = view.owned();
    if read.is_none() & view.reader.account.is_some() {
        return page.child(computers::unread(view, ladder, theme, cx));
    }
    page.child(where_it_runs(part, read, ladder, theme))
        .child(on_the_readers(view, program, part, read, ladder, theme, cx))
}

/// None for a program that needs nothing of a computer but to run there.
fn asks(part: &Part, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let grants = part.asks.grants.grants.iter();
    let grants = grants.map(|grant| asks_to(*grant).to_owned());
    let targets = part.asks.grants.targets.iter();
    let targets = targets.map(|target| writes_to(target));
    let optional = part.asks.optional.iter().map(|grant| if_allowed(*grant));
    let asks: Vec<String> = grants.chain(targets).chain(optional).collect();
    let section = (!asks.is_empty()).then(|| design::section(theme))?;
    let section = section.child(design::quiet(say!(part_of_this_app_runs), theme));
    Some(section.children(asks.into_iter().map(|words| asked(words, ladder))))
}

fn where_it_runs(part: &Part, read: Option<&Read>, ladder: &Ladder, theme: &Theme) -> Div {
    let drawn = div()
        .id("nodes-running-on")
        .child(runs_on(part, read, str::to_owned));
    let drawn = design::read_as(drawn, runs_on(part, read, design::spelled));
    design::section(theme).child(design::fact(say!(runs_on), drawn, ladder, theme))
}

fn runs_on(part: &Part, read: Option<&Read>, letters: fn(&str) -> String) -> String {
    if part.runs_on.is_empty() {
        return say!(no_computer_yet_so_this).to_owned();
    }
    let name = |key: &Vec<u8>| {
        let own = read.filter(|read| read.computers.of(key).is_some());
        own.map_or_else(
            || letters(&short(key)),
            |read| computers::named_apart(read, key, letters),
        )
    };
    let shown: Vec<String> = part.runs_on.iter().take(NAMED).map(name).collect();
    let shown = shown.join(", ");
    match (part.runs_on.len().saturating_sub(NAMED), part.more) {
        (_, true) => say!(shown_and_more, shown),
        (0, false) => shown,
        (rest, false) => say!(shown_and_rest_more, shown, rest),
    }
}

/// Its switch on each of the reader's computers. One that asks for what this page has no word for can only be
/// switched off: nobody agrees to what is not said to them.
fn on_the_readers(
    view: &Nodes,
    program: &str,
    part: &Part,
    read: Option<&Read>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let unnamed = part.unnamed();
    let mine = read.into_iter().flat_map(|read| {
        let mine = read.computers.mine.iter();
        mine.filter_map(move |computer| Some((read, computer, computer.does(program)?)))
    });
    let on = mine.filter(|(_, _, does)| does.is_on() | unnamed.is_none());
    let rows = on.enumerate().map(|(index, (read, computer, does))| {
        let here = read.is_here(&computer.key);
        let called = computers::Called {
            title: computers::named_apart(read, &computer.key, str::to_owned),
            says: here.then(|| design::capital(say!(this_computer))),
        };
        computers::switched(view, read, computer, index, does, called, ladder, theme, cx)
    });
    let rows: Vec<Div> = rows.collect();
    let why = (rows.is_empty()).then(|| unnamed.unwrap_or(say!(you_have_no_computer_here)));
    let why = why.map(|why| design::quiet(why, theme).id("nodes-running-on-none"));
    let head = computers::head("nodes-running-yours", say!(your_computers), ladder);
    design::section(theme)
        .child(head)
        .children(rows)
        .children(why)
}

/// That the network has yet to let it do its work on a computer, and the way to where that is voted.
fn waits(view: &Nodes, program: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let open = parts::link_to_app(view, program).map(|link| {
        let (id, label) = ("nodes-running-to-software", say!(open_software));
        let open = design::open_button(id, label, link, ladder, theme);
        div().flex().child(open.small())
    });
    let words = design::quiet(words::app_updated_first(program), theme);
    design::section(theme)
        .child(words.id("nodes-running-waits"))
        .children(open)
}
