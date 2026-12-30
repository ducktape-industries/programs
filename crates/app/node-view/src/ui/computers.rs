//! The reader's own computers on screen: their rows in the list, the page of the line that adds one,
//! and one computer's page with what it may do and what its owner allows there, what it asks in its
//! place, and the one that asks to be the reader's.
use hosting_view::{Able, Answers, Asks, AtWork, Computer, Does, May, Stands, Whom};
use view::design::{Kind, Ladder, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Toggled};

use super::{lending, limits, list, parts, taking};
use crate::computers::{Asked, Line, Read, Refused, Seat, Switch, short};
use crate::whom::named_in;
use crate::{Nodes, Pick, words};

const COPY: &str = "nodes-line-copy";
const SHOWN_OF_A_TEXT: usize = 18;
const ENDS_OF_A_TEXT: usize = 4;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(super) fn moves(
    stop: Option<&'static str>,
    cx: &mut Context<Nodes>,
    does: impl Fn(&mut Nodes, &mut Context<Nodes>) + 'static,
) -> Click {
    Box::new(
        cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
            does(view, cx);
            if let Some(stop) = stop.filter(|_| !window.touch()) {
                window.focus(stop);
            }
        }),
    )
}

pub(super) fn network(view: &Nodes) -> String {
    let tip = view.tip();
    let network = tip.status.ready().map(|status| status.chain_id.clone());
    network.unwrap_or_else(|| say!(this_network).to_owned())
}

fn toned(
    id: &'static str,
    words: impl Into<SharedString>,
    tone: Hsla,
    ladder: &Ladder,
) -> Stateful<Div> {
    div()
        .id(id)
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(words.into())
}

pub(super) fn verbs(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .pt(design::space::XS)
        .children(buttons)
}

pub(super) fn head(
    id: &'static str,
    title: impl Into<SharedString>,
    ladder: &Ladder,
) -> Stateful<Div> {
    let title = div()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(title.into());
    parts::title(id, title)
}

pub(super) fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    kind: Kind,
    press: Click,
    ladder: &Ladder,
    theme: &Theme,
) -> design::Button<Click> {
    design::button(id, label, ladder, theme, press).kind(kind)
}

pub(super) fn refusal(
    view: &Nodes,
    key: &[u8],
    of_a_rule: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let stands =
        |refused: &&Refused| refused.key == key && refused.is_of_what_is_allowed() == of_a_rule;
    let refused = view.owned.refused.as_ref().filter(stands)?;
    let line = toned(
        "nodes-computer-refused",
        refused.why.clone(),
        theme.danger,
        ladder,
    );
    Some(design::alerted(line))
}

fn status(key: &[u8], read: &Read, theme: &Theme) -> AnyElement {
    let id = ElementId::Name(format!("nodes-computer-status-{}", abi::hex(key)).into());
    let Some(computer) = read.computers.of(key) else {
        return design::status(id, say!(asks_to_be_yours), Tone::Warning, theme).into_any_element();
    };
    let word = match computer.runs() {
        0 => say!(nothing_on_yet).to_owned(),
        runs => words::runs(runs),
    };
    let word = div().id(id).flex_none().child(word);
    word.text_color(theme.muted).into_any_element()
}

fn state_heard(key: &[u8], read: &Read) -> String {
    match read.computers.of(key).map(Computer::runs) {
        None => say!(asks_to_be_yours).to_owned(),
        Some(0) => say!(nothing_on_yet).to_owned(),
        Some(runs) => words::runs(runs),
    }
}

pub(super) fn rows(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    if view.storages.reader.is_none() {
        return Vec::new();
    }
    let head = design::section_head("nodes-computers", say!(your_computers), ladder, theme);
    let read = match &*view.owned.read {
        Loadable::Ready(read) | Loadable::Reloading(read, _) => read,
        Loadable::Failed(refusal) => {
            let retry = moves(None, cx, |view, cx| view.read_computers(cx));
            let why = design::sentence(refusal);
            let refused = design::refused("nodes-computers", why, ladder, theme, retry);
            return vec![head.into_any_element(), refused.into_any_element()];
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "nodes-computers-loading";
            let reads = design::coming(id, say!(reading_your_computers), ladder, theme);
            let reads = reads.rows(design::Lead::Icon, 1).build();
            return vec![head.into_any_element(), reads.into_any_element()];
        }
    };
    let keys = read.keys();
    let count = (!keys.is_empty()).then(|| design::grouped(keys.len() as u64));
    let mut rows = vec![head.children(count).into_any_element()];
    for key in keys {
        rows.push(row(view, read, key, one_page, ladder, theme, cx).into_any_element());
    }
    rows.push(adds(view, one_page, ladder, theme, cx).into_any_element());
    rows
}

pub(super) fn row_key(key: &[u8]) -> String {
    format!("nodes-computer-{}", abi::hex(key))
}

fn row(
    view: &Nodes,
    read: &Read,
    key: Vec<u8>,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let day = read.day(&key);
    let name_tells = !read.shares_its_name(&key);
    let known_by_name = read.computers.of(&key).filter(|_| name_tells);
    let runs = known_by_name.filter(|computer| computer.runs() > 0);
    let (which, then) = match (read.is_here(&key), known_by_name) {
        (true, _) => (Some(say!(this_computer).to_owned()), words::joined(day)),
        (false, Some(_)) => (None, words::added(day)),
        (false, None) => (Some(words::key(&short(&key))), words::joined(day)),
    };
    let what_runs = runs.map(|computer| {
        let titles = computer.on().map(|does| does.title.clone()).collect();
        words::what_runs(titles, computer.others)
    });
    let caption: Vec<String> = which.into_iter().chain(what_runs.or(then)).collect();
    let name = read.name(&key);
    let node = view.node_of(&key);
    let member = node.as_deref().and_then(|node| view.member(node));
    let seat = member.map(|member| list::seat(view, member));
    let is_this = node.is_some_and(|node| view.tip().is_this(&node));
    let disk = is_this.then(|| view.storage().disk()).flatten();
    let says = [Some(state_heard(&key, read)), seat.clone()];
    let says = says.into_iter().flatten().chain([caption.join(", ")]);
    let says = says.collect::<Vec<String>>().join(". ");
    let seat = seat.map(|seat| list::caption_line(seat, ladder, theme).into_any_element());
    let disk = disk.map(|disk| list::storage_meter(disk, ladder, theme));
    let picked = view.picks(|picked| read.own(picked).as_ref() == Some(&key));
    list::row(
        row_key(&key),
        "server",
        design::row_title(name.clone(), ladder, theme).into_any_element(),
        status(&key, read, theme),
        caption.join(" · "),
        seat.into_iter().chain(disk).collect(),
        list::picked(one_page, picked),
        Pick::Computer(key),
        (name, says),
        ladder,
        theme,
        cx,
    )
}

fn adds(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let picked = list::picked(one_page, view.pick == Pick::Adding);
    let opens = moves(
        picked.is_none().then_some("nodes-picked-back"),
        cx,
        |view, cx| {
            view.add_computer(false, cx);
        },
    );
    let row = design::row(list::ADD_ROW, ladder, theme)
        .flex_none()
        .child(design::lead(
            design::icon("plus", ladder.icon_row).text_color(theme.muted),
        ))
        .child(design::row_title(say!(add_computer), ladder, theme));
    let row = design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(say!(add_computer))
        .focusable()
        .on_click(opens);
    match picked {
        Some(true) => row.bg(theme.accent_soft).aria_toggled(Toggled::True),
        Some(false) => row.aria_toggled(Toggled::False),
        None => row,
    }
}

fn drawn_short(line: &str) -> String {
    let parts = line.split('\'').enumerate().map(|(at, part)| {
        let letters: Vec<char> = part.chars().collect();
        let is_a_text = at % 2 == 1 && letters.len() > SHOWN_OF_A_TEXT + ENDS_OF_A_TEXT;
        if !is_a_text {
            return part.to_owned();
        }
        let starts: String = letters[..SHOWN_OF_A_TEXT].iter().collect();
        let ends: String = letters[letters.len() - ENDS_OF_A_TEXT..].iter().collect();
        format!("{starts}…{ends}")
    });
    parts.collect::<Vec<_>>().join("'")
}

pub(super) fn called(view: &Nodes, accounts: &[u64]) -> Vec<String> {
    let names = accounts.iter().map(|account| view.account_name(*account));
    names.collect()
}

/// Why there is no line and the way to try again. While it is tried the sentence stands as it stood.
fn no_line(
    why: String,
    is_tried: bool,
    again: Click,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    match is_tried {
        true => design::refused_again("nodes-line", why, ladder, theme),
        false => design::refused("nodes-line", why, ladder, theme, again),
    }
}

/// The line as it is shown, the press that copies it whole and the wait for its computer.
fn made(
    view: &Nodes,
    line: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> [AnyElement; 3] {
    let shown = div()
        .id("nodes-line")
        .p(design::space::MD)
        .bg(theme.surface)
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .child(drawn_short(&line));
    let copies = cx.listener(move |_: &mut Nodes, _: &ClickEvent, _, cx| {
        design::copies(line.clone(), COPY, |view: &mut Nodes| &mut view.answers, cx);
    });
    let copy = design::button(COPY, say!(copy_line), ladder, theme, copies)
        .kind(Kind::Primary)
        .result(say!(copied), view.answers.of(COPY, cx));
    let comes = match view.owned.line.is_full() {
        true => say!(waiting_for_computer_it_shows_up),
        false => say!(waiting_for_computer_it_shows),
    };
    [
        shown.into_any_element(),
        verbs([copy.into_any_element()]).into_any_element(),
        design::under_way("nodes-line-waiting", comes, theme).into_any_element(),
    ]
}

pub(super) fn adding(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let network = network(view);
    let shown = meeting_view::ui::Shown {
        chain: view.chain.as_deref().unwrap_or_default(),
        reader: view.storages.reader,
        ladder,
        theme,
    };
    let meeting = &view.owned.meeting;
    let elsewhere = meeting_view::ui::elsewhere(meeting, Some(&network), shown, cx);
    let Some(elsewhere) = elsewhere else {
        return line_page(view, one_page, &network, ladder, theme, cx);
    };
    match meeting.names_no_server() {
        true => line_page(view, one_page, &network, ladder, theme, cx)
            .child(design::section(theme).child(elsewhere)),
        false => {
            let (title, page) = page(view, one_page, ladder);
            page.child(design::section(theme).children(title).child(elsewhere))
        }
    }
}

/// The page that adds a computer with nothing on it yet, and its title where it is not told above.
fn page(view: &Nodes, one_page: bool, ladder: &Ladder) -> (Option<Stateful<Div>>, Stateful<Div>) {
    let title = (!one_page).then(|| head("nodes-adding-title", adding_title(view), ladder));
    (title, div().id("nodes-adding").flex().flex_col())
}

fn line_page(
    view: &Nodes,
    one_page: bool,
    network: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let (title, page) = page(view, one_page, ladder);
    let quiet = |words: &'static str| design::quiet(words, theme);
    let is_full = view.owned.line.is_full();
    let what = is_full.then(|| design::quiet(words::full_node(network), theme));
    let lead = design::section(theme).children(title).children(what);
    let needs_none = (!is_full).then(|| quiet(say!(computer_with_the_app_needs_none)));
    let read = &view.owned.read;
    if let Some(refusal) = read.unread() {
        let again = moves(None, cx, |view, cx| view.read_computers(cx));
        let why = design::sentence(refusal);
        let refused = no_line(why, read.is_tried(), again, ladder, theme);
        return page.child(lead.child(refused));
    }
    let (line, asks, nearby, notes) = match &view.owned.line {
        Line::Made {
            line,
            asks,
            nearby,
            notes,
            ..
        } if view.owned().is_some() => (line.clone(), *asks, *nearby, notes),
        Line::Refused { why, .. }
        | Line::Making {
            again: Some(why), ..
        } => {
            let is_tried = matches!(view.owned.line, Line::Making { .. });
            let again = moves(None, cx, move |view, cx| view.make_line(is_full, cx));
            let refused = no_line(why.clone(), is_tried, again, ladder, theme);
            let needs_none = needs_none.map(|words| design::section(theme).child(words));
            return page.child(lead.child(refused)).children(needs_none);
        }
        Line::Elsewhere { why } => {
            let goes = say!(this_app_cant_make_its_line);
            let goes = toned("nodes-line-elsewhere", goes, theme.foreground, ladder);
            let lead = lead.child(design::announced(goes));
            return page.child(lead.child(design::quiet(why.clone(), theme)));
        }
        Line::InTheApp => {
            let words = words::line_is_made_in_the_app(network);
            let words = toned("nodes-line-in-the-app", words, theme.foreground, ladder);
            let needs_none = needs_none.map(|words| design::section(theme).child(words));
            let lead = lead.child(design::announced(words));
            return page.child(lead).children(needs_none);
        }
        Line::None | Line::Waits { .. } | Line::Making { .. } | Line::Made { .. } => {
            let making = design::under_way("nodes-line-making", say!(making_line), theme);
            return page.child(lead.child(making));
        }
    };
    let paste = match is_full {
        true => say!(paste_this_line_on_computer_that),
        false => say!(open_terminal_on_computer_you),
    };
    let nearby = nearby.then(|| design::quiet(meeting_view::ui::nearby(Some(network)), theme));
    let lead = lead
        .child(quiet(paste))
        .children(nearby)
        .children(made(view, line, ladder, theme, cx))
        .children(notes.iter().map(|note| design::quiet(note.clone(), theme)));
    let notes = design::section(theme)
        .child(quiet(say!(nothing_runs_on_that_computer)))
        .child(quiet(words::works_once(is_full, asks)))
        .children(needs_none);
    let above = match one_page {
        true => "nodes-picked-back",
        false => list::ADD_ROW,
    };
    let instead = match view.owned.meeting.names_no_server() {
        true => design::section(theme).child(design::quiet(
            words::full_node_needs_a_server(network),
            theme,
        )),
        false => {
            let instead = moves(Some(above), cx, |view, cx| view.add_computer(true, cx));
            design::section(theme).child(goes_on(
                "nodes-full",
                say!(make_it_full_node_instead).to_owned(),
                words::full_node_keeps(network),
                instead,
                ladder,
                theme,
            ))
        }
    };
    let instead = (!is_full).then_some(instead);
    page.child(lead).child(notes).children(instead)
}

pub(super) fn adding_title(view: &Nodes) -> &'static str {
    match view.owned.line.is_full() {
        true => say!(add_full_node),
        false => say!(add_computer),
    }
}

fn goes_on(
    id: &'static str,
    title: String,
    about: String,
    press: Click,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().text_type(ladder.body).child(title.clone()))
        .child(design::quiet(about.clone(), theme));
    let line = div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.hit)
        .role(Role::Button)
        .aria_label(title)
        .aria_description(about)
        .focusable()
        .on_click(press)
        .child(words)
        .child(design::chevron(ladder, theme));
    design::pressed_row(line, ladder)
}

pub(super) fn computer(
    view: &Nodes,
    key: &[u8],
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let page = div().id("nodes-computer").flex().flex_col();
    let Some(read) = view.owned() else {
        if view.storages.reader.is_none() {
            let not_yours = design::quiet(say!(this_computer_is_not_one), theme);
            return page.child(design::section(theme).child(not_yours));
        }
        if let Loadable::Failed(refusal) = &*view.owned.read {
            let retry = moves(None, cx, |view, cx| view.read_computers(cx));
            let why = design::sentence(refusal);
            return page.child(design::refused("nodes-computer", why, ladder, theme, retry));
        }
        let id = "nodes-computer-loading";
        let comes = design::coming(id, say!(reading_your_computers), ladder, theme);
        let comes = comes.head(design::Lead::Icon).facts(3);
        return page.child(comes.rows(design::Lead::Nothing, 2).build());
    };
    let Some(computer) = read.computers.of(key) else {
        return page.child(match read.computers.asks(key) {
            Some(_) => asks(view, read, key, one_page, ladder, theme, cx),
            None => {
                design::section(theme).child(design::quiet(say!(this_computer_is_not_one), theme))
            }
        });
    };
    match &view.owned.asked {
        Some(Asked::Who { program, then }) => {
            if let Some(does) = computer.does(program) {
                return page.child(who(view, read, key, does, then, ladder, theme, cx));
            }
        }
        Some(Asked::Limits(entries)) => {
            return page.child(limits::asked(
                view, read, computer, entries, ladder, theme, cx,
            ));
        }
        Some(Asked::Remove) => {
            return page.child(remove(view, read, computer, ladder, theme, cx));
        }
        None => {}
    }
    page.child(standing(view, read, key, one_page, ladder, theme))
        .children(keeps_the_network(view, key, ladder, theme, cx))
        .child(may_do(view, read, computer, ladder, theme, cx))
        .children(limits::section(view, read, computer, ladder, theme, cx))
        .child(allows(view, read, computer, ladder, theme, cx))
        .child(removes(view, computer, ladder, theme, cx))
}

/// The computer by its name, its fingerprint as the app names it where it asks to let a program do
/// something there, and with `says_its_key` its key.
fn named(
    read: &Read,
    key: &[u8],
    says_its_key: bool,
    day: Option<String>,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let here = read.is_here(key).then(|| say!(this_computer).to_owned());
    let since: Vec<String> = day.into_iter().chain(here).collect();
    let (short, print) = (short(key), design::fingerprint(key));
    let told = |letters: fn(&str) -> String| {
        let key = says_its_key.then(|| words::key(&letters(&short)));
        let print = words::fingerprint(&letters(&print));
        key.into_iter().chain([print]).chain(since.clone())
    };
    let drawn = told(str::to_owned).collect::<Vec<_>>().join(" · ");
    let heard = told(design::spelled).collect::<Vec<_>>().join(", ");
    let which = design::quiet(drawn, theme).id("nodes-computer-key");
    let which = design::read_as(which, heard);
    let (title, below) = match one_page {
        true => (which.into_any_element(), None),
        false => {
            let name = head("nodes-computer-title", read.name(key), ladder);
            (name.into_any_element(), Some(which))
        }
    };
    let line = design::section_bar(title, status(key, read, theme));
    design::section(theme).child(line).children(below)
}

fn standing(
    view: &Nodes,
    read: &Read,
    key: &[u8],
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let came = view.owned.came.as_deref() == Some(key);
    let computer = read.computers.of(key).filter(|_| came);
    let came = computer.map(|computer| {
        let works = computer.on().filter(|does| does.works()).count();
        let words = words::it_came(&read.name(key), computer.on().count(), works);
        design::announced(toned("nodes-computer-came", words, theme.success, ladder))
    });
    let unheard = read.computers.of(key).and_then(|computer| {
        let why = computer.unheard.as_deref()?;
        let words = words::cannot_write(&read.name(key), &network(view), why);
        let line = toned("nodes-computer-unheard", words, theme.warning, ladder);
        Some(design::announced(line))
    });
    let day = words::joined(read.day(key));
    let page = named(read, key, true, day, one_page, ladder, theme);
    page.children(came).children(unheard)
}

/// The way to what its node keeps and how it votes, and whose votes nobody is asked for.
fn keeps_the_network(
    view: &Nodes,
    key: &[u8],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let node = view.node_of(key)?;
    let member = view.member(&node);
    let title = match member {
        Some(member) => list::seat(view, member),
        None => say!(follows_the_network).to_owned(),
    };
    let about = match view.tip().is_this(&node) {
        true => say!(its_storage_and_traffic_here),
        false => say!(what_this_node_hears_of_it),
    };
    let asked = member.and_then(|member| taking::block(view, member, ladder, theme, cx));
    let opens = moves(Some("nodes-picked-back"), cx, move |view, cx| {
        view.choose(Pick::Member(node.clone()), cx)
    });
    let opens = goes_on(
        "nodes-computer-node",
        title,
        about.to_owned(),
        opens,
        ladder,
        theme,
    );
    Some(design::section(theme).child(opens).children(asked))
}

fn may_do(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let mut section =
        design::section(theme).child(head("nodes-computer-may", say!(what_it_may_do), ladder));
    for (index, does) in computer.does.iter().enumerate() {
        section = section.child(may(view, read, computer, index, does, ladder, theme, cx));
    }
    let others = &read.computers.others;
    let others = (!others.is_empty()).then(|| at_work(view, others, ladder, theme, cx));
    section
        .children(others)
        .children(refusal(view, &computer.key, false, ladder, theme))
}

fn at_work(
    view: &Nodes,
    others: &[AtWork],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let is_open = view.owned.unfolds_the_others;
    let title = words::more_apps(others.len());
    let toggle = moves(None, cx, Nodes::fold_the_others);
    let held = is_open.then(|| {
        let apps = others.iter().map(|app| works(view, app, ladder, theme));
        let lead = design::quiet(say!(each_opens_in_software), theme);
        let rows = div().flex().flex_col().children(apps);
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(lead)
            .child(rows)
    });
    folded("nodes-more-apps", title, toggle, held, ladder, theme)
}

/// A line that opens what it names in place.
fn folded(
    id: &'static str,
    title: String,
    toggle: Click,
    held: Option<Div>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let is_open = held.is_some();
    let (tone, weight) = match is_open {
        true => (theme.foreground, FontWeight::MEDIUM),
        false => (theme.muted, FontWeight::NORMAL),
    };
    let named = div()
        .flex_1()
        .text_type(ladder.secondary)
        .text_color(tone)
        .font_weight(weight)
        .child(title.clone());
    let head = div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.hit)
        .role(Role::Button)
        .aria_label(title)
        .aria_expanded(is_open)
        .focusable()
        .on_click(toggle)
        .child(named)
        .child(design::fold_mark(is_open, ladder.icon_row).text_color(theme.faint));
    let holds = ElementId::Name(format!("{id}-held").into());
    div()
        .flex()
        .flex_col()
        .child(design::pressed_row(head, ladder))
        .child(design::unfolded(holds, held))
}

fn works(view: &Nodes, app: &AtWork, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let line = AppLine {
        program: &app.program,
        title: &app.title,
        beside: Some(words::on_computers(app.on)),
        says: app.says.iter().cloned().collect(),
        fails: None,
    };
    app_line(view, line, ladder, theme)
}

/// A program by its name, with what is said of it on a computer.
pub(super) struct AppLine<'a> {
    pub(super) program: &'a str,
    pub(super) title: &'a str,
    pub(super) beside: Option<String>,
    pub(super) says: Vec<String>,
    pub(super) fails: Option<String>,
}

/// Its press opens the program in Software.
pub(super) fn app_line(
    view: &Nodes,
    app: AppLine,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let link = parts::link_to_app(view, app.program);
    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        if let Some(link) = &link {
            cx.host().open_link(link);
        }
    };
    let heard = app.says.iter().chain(&app.fails).chain(&app.beside);
    let heard: Vec<&str> = heard.map(String::as_str).collect();
    let heard = heard.join(" ");
    let title = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .font_weight(FontWeight::MEDIUM)
        .child(app.title.to_owned());
    let beside = app
        .beside
        .map(|beside| design::quiet(beside, theme).flex_none());
    let line = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(title)
        .children(beside)
        .child(design::chevron(ladder, theme));
    let says = app.says.into_iter().map(|says| design::quiet(says, theme));
    let fails = app.fails.map(|fails| {
        let line = div().text_type(ladder.secondary);
        line.text_color(theme.warning).child(fails)
    });
    let row = div()
        .id(ElementId::Name(format!("nodes-app-{}", app.program).into()))
        .flex()
        .flex_col()
        .justify_center()
        .min_h(ladder.hit)
        .py(design::space::XS)
        .role(Role::Link)
        .aria_label(app.title.to_owned())
        .aria_description(heard)
        .focusable()
        .on_click(open)
        .child(line)
        .children(says)
        .children(fails);
    design::pressed_row(row, ladder)
}

#[allow(clippy::too_many_arguments)]
fn may(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    index: usize,
    does: &Does,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let (key, program) = (computer.key.clone(), does.program.clone());
    let toggle = moves(None, cx, move |view, cx| {
        view.switch(key.clone(), program.clone(), cx);
    });
    let is_on = matches!(does.stands, Stands::On { .. });
    let switch = Switch::Program(does.program.clone());
    let asks_more = (does.title.as_str(), switch.clone(), &does.asks);
    let takes_it = does.able.is_enough() && does.stands == Stands::Off;
    let enabled = (is_on || takes_it) && !view.owned.is_busy();
    let control = design::switch(
        ElementId::Name(format!("nodes-may-{index}").into()),
        does.title.clone(),
        view.reads_on(&computer.key, &switch, is_on),
        enabled,
        ladder,
        theme,
        toggle,
    );
    let row = design::setting_row(
        ElementId::Name(format!("nodes-may-{index}-row").into()),
        does.title.clone(),
        does.says.clone(),
        control,
        ladder,
        theme,
    );
    let can = words::can(&does.may, &does.waits, is_on).filter(|_| is_on);
    let more = is_on.then(|| more(view, computer, asks_more, ladder, theme, cx));
    let whom = match takes_it {
        true => Some(whom_once_on(view, read, does, theme)),
        false => whom(view, does, index, ladder, theme, cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row.border_b_0().pb_0())
        .children(whom)
        .children(why(read, computer, does, index, ladder, theme))
        .children(can.map(|can| design::quiet(can, theme)))
        .children(more.flatten())
}

fn allows(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let stands_among_the_let = |app: &&May| view.owned.stands_among_the_let(app);
    let (is_let, asks): (Vec<&May>, Vec<&May>) =
        computer.may.iter().partition(stands_among_the_let);
    let is_open = view.owned.unfolds_what_asks;
    let title = words::more_ask(asks.len());
    let is_asked = !asks.is_empty();
    let rows = |apps: Vec<&May>, cx: &mut Context<Nodes>| {
        let rows = apps.into_iter();
        let rows = rows.map(|app| app_lets(view, computer, app, ladder, theme, cx));
        rows.collect::<Vec<_>>()
    };
    let is_let = rows(is_let, cx);
    let (asks, let_since) = match is_open {
        true => {
            let held = div().flex().flex_col().gap(design::space::SM);
            (Some(held.children(rows(asks, cx))), Vec::new())
        }
        false => {
            let let_since = asks.into_iter().filter(|app| app.is_let()).collect();
            (None, rows(let_since, cx))
        }
    };
    let toggle = moves(None, cx, Nodes::fold_what_asks);
    let asks = is_asked.then(|| folded("nodes-more-ask", title, toggle, asks, ladder, theme));
    design::section(theme)
        .child(head("nodes-computer-allows", say!(what_you_allow), ladder))
        .child(network_runs(view, read, computer, ladder, theme, cx))
        .children(is_let)
        .children(asks)
        .children(let_since)
        .children(refusal(view, &computer.key, true, ladder, theme))
}

fn network_runs(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let key = computer.key.clone();
    let toggle = moves(None, cx, move |view, cx| {
        view.let_network_place(key.clone(), cx)
    });
    let may = computer.network_places;
    let title = words::let_run_apps(&network(view), &read.name(&computer.key));
    let control = design::switch(
        "nodes-allow-network",
        title.clone(),
        view.reads_on(&computer.key, &Switch::NetworkPlaces, may),
        !view.owned.is_busy(),
        ladder,
        theme,
        toggle,
    );
    let says = words::network_places(may);
    let row = design::setting_row(
        "nodes-allow-network-row",
        title,
        says,
        control,
        ladder,
        theme,
    );
    row.border_b_0().pb_0()
}

fn app_lets(
    view: &Nodes,
    computer: &Computer,
    app: &May,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let (key, pressed) = (computer.key.clone(), app.clone());
    let toggle = moves(None, cx, move |view, cx| {
        view.lets_or_takes_back(key.clone(), pressed.clone(), cx)
    });
    let switch = Switch::Lets(app.program.clone());
    let id = format!("nodes-allow-{}", app.program);
    let control = design::switch(
        ElementId::Name(id.clone().into()),
        app.title.clone(),
        view.reads_on(&computer.key, &switch, app.is_let()),
        !view.owned.is_busy(),
        ladder,
        theme,
        toggle,
    );
    let row = design::setting_row(
        ElementId::Name(format!("{id}-row").into()),
        app.title.clone(),
        words::lets(app),
        control,
        ladder,
        theme,
    );
    let asks_more = (app.title.as_str(), switch, &app.asks);
    let more = app
        .is_let()
        .then(|| more(view, computer, asks_more, ladder, theme, cx));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row.border_b_0().pb_0())
        .children(more.flatten())
}

/// What a program that may do something there asks for beside it, as after an update, and the yes to it.
fn more(
    view: &Nodes,
    computer: &Computer,
    (title, switch, asks): (&str, Switch, &Asks),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let (Switch::Program(program) | Switch::Lets(program)) = &switch else {
        return None;
    };
    if asks.powers.is_empty() {
        return None;
    }
    let id = ElementId::Name(format!("nodes-more-{program}").into());
    let (key, all) = (computer.key.clone(), asks.clone());
    let lets = moves(None, cx, move |view, cx| {
        view.lets(key.clone(), switch.clone(), all.clone(), cx)
    });
    let allow = design::button(id, say!(allow_that_too), ladder, theme, lets)
        .small()
        .named(format!("{}: {title}", say!(allow_that_too)))
        .enabled(!view.owned.is_busy());
    let words = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .child(words::now_asks(&asks.powers));
    let line = div().flex().items_center().gap(design::space::SM);
    Some(line.child(words).child(allow))
}

/// Whom a press on the switch lets in, which the press then does.
fn whom_once_on(view: &Nodes, read: &Read, does: &Does, theme: &Theme) -> Div {
    let words = match view.would_answer(does) {
        Answers::Anyone => {
            let kept_back = match does.for_owners {
                true => does.asks_its_owner_alone(),
                false => Vec::new(),
            };
            words::once_on_for_anyone(&network(view), &kept_back)
        }
        Answers::ItsOwners { .. } => {
            words::once_on_for_all_mine(&called(view, &read.computers.lent))
        }
        Answers::Named(named) => words::once_on_for_named(&called(view, &named)),
    };
    design::quiet(words, theme)
}

fn whom(
    view: &Nodes,
    does: &Does,
    index: usize,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let Stands::On { answers, .. } = &does.stands else {
        return None;
    };
    let read = view.owned()?;
    let has_agents = read.has_agents();
    let called = |accounts: &[u64]| called(view, accounts);
    let (words, may_change) = match answers {
        Answers::Anyone => (words::for_anyone(&network(view)), does.for_owners),
        Answers::ItsOwners { beside } => {
            let others = [called(&read.computers.lent), called(beside)].concat();
            (words::for_all_mine(&others, has_agents), true)
        }
        Answers::Named(named) => {
            let words = words::for_named(&called(named), has_agents, &network(view));
            let may_choose = !(read.agents.is_empty() && named.is_empty());
            let may_change = does.for_owners || may_choose;
            (words, may_change)
        }
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .child(words);
    let changes = may_change.then(|| {
        let asked = does.clone();
        let change = moves(Some("nodes-who-save"), cx, move |view, cx| {
            view.ask_who(&asked, cx)
        });
        let id = ElementId::Name(format!("nodes-may-{index}-change").into());
        design::button(id, say!(change), ladder, theme, change)
            .kind(Kind::Quiet)
            .small()
            .named(format!("{}: {}", say!(change), does.title))
            .enabled(!view.owned.is_busy())
    });
    let line = div().flex().items_center().gap(design::space::SM);
    Some(line.child(words).children(changes))
}

fn why(
    read: &Read,
    computer: &Computer,
    does: &Does,
    index: usize,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let (words, color) = match (&does.stands, &does.able) {
        (
            Stands::On {
                fails: Some(why), ..
            },
            _,
        ) => (words::fails(why), theme.warning),
        (_, Able::Yes) => return None,
        (_, Able::Partly(whys)) => {
            let name = read.name(&computer.key);
            (words::can_in_part(&name, whys), theme.muted)
        }
        (_, Able::No(whys)) => {
            let name = read.name(&computer.key);
            let here = read.is_here(&computer.key);
            (words::cannot(&name, whys, here), theme.warning)
        }
    };
    let line = div()
        .id(ElementId::Name(format!("nodes-may-{index}-why").into()))
        .text_type(ladder.secondary)
        .text_color(color)
        .child(words);
    Some(design::announced(line))
}

fn removes(
    view: &Nodes,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let seat = view.seat(computer);
    if seat == Some(Seat::Votes { others: 0 }) {
        let stays = design::quiet(words::STAYS, theme).id("nodes-computer-stays");
        return design::section(theme).child(stays);
    }
    let ask = moves(Some("nodes-remove-no"), cx, |view, cx| {
        view.ask_to_remove(cx)
    });
    let label = words::remove_from(&network(view));
    let ask = button(
        "nodes-computer-remove",
        label,
        Kind::Outline,
        ask,
        ladder,
        theme,
    )
    .enabled(!view.owned.is_busy() & seat.is_some());
    design::section(theme).child(verbs([ask.into_any_element()]))
}

pub(super) fn cancels(
    id: &'static str,
    back_to: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let cancel = moves(Some(back_to), cx, |view, cx| view.back(cx));
    button(id, say!(cancel), Kind::Outline, cancel, ladder, theme).into_any_element()
}

fn box_of(
    view: &Nodes,
    id: String,
    label: String,
    on: bool,
    tick: Click,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let enabled = !view.owned.is_busy();
    let id = ElementId::Name(id.into());
    design::checkbox(id, label, on, enabled, ladder, theme, tick)
}

#[allow(clippy::too_many_arguments)]
fn who(
    view: &Nodes,
    read: &Read,
    key: &[u8],
    does: &Does,
    then: &Whom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let name = read.name(key);
    let title = words::who_may(&does.title, &name);
    let is_for_everyone = matches!(
        &does.stands,
        Stands::On {
            answers: Answers::Anyone,
            ..
        }
    );
    let narrows = is_for_everyone.then(|| words::no_longer_for_anyone(&network(view)));
    let mut section = design::section(theme)
        .child(head("nodes-who-title", title, ladder))
        .children(narrows.map(|words| design::quiet(words, theme)));
    let all_mine = matches!(then.answers, Answers::ItsOwners { .. });
    let answers_the_owners = does.for_owners || all_mine;
    if answers_the_owners {
        let id = "nodes-who-mine".to_owned();
        let label = say!(all_my_agents_new_ones).to_owned();
        let tick = moves(None, cx, |view, cx| view.tick_all_mine(cx));
        section = section.child(box_of(view, id, label, all_mine, tick, ladder, theme));
    }
    let boxes = named_boxes(view, does, then, ladder, theme, cx);
    match all_mine {
        true => {
            let only_here = (!boxes.is_empty()).then(|| words::only_on(&name));
            section = section
                .child(
                    design::section_head(
                        "nodes-lent",
                        say!(also_on_all_your_computers),
                        ladder,
                        theme,
                    )
                    .px_0(),
                )
                .children(lent_boxes(view, then, ladder, theme, cx))
                .child(lending::picks(view, ladder, theme, cx))
                .child(design::quiet(say!(whoever_is_let_in_here), theme))
                .children(only_here.map(|words| {
                    design::section_head("nodes-only-here", words, ladder, theme).px_0()
                }))
                .children(boxes);
        }
        false => {
            section = section
                .children(boxes)
                .child(design::quiet(words::left_out(&name), theme));
        }
    }
    let saved = key.to_vec();
    let save = moves(None, cx, move |view, cx| view.save_who(saved.clone(), cx));
    let save = button(
        "nodes-who-save",
        say!(save),
        Kind::Primary,
        save,
        ladder,
        theme,
    )
    .busy(view.owned.is_busy());
    let cancel = cancels("nodes-who-no", "nodes-computer-remove", ladder, theme, cx);
    section
        .child(verbs([save.into_any_element(), cancel]))
        .children(refusal(view, key, false, ladder, theme))
}

fn named_boxes(
    view: &Nodes,
    does: &Does,
    then: &Whom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<Stateful<Div>> {
    let ticked = named_in(&then.answers);
    let each = view.may_be_named(does).into_iter().map(|named| {
        let account = named.account;
        let tick = moves(None, cx, move |view, cx| view.tick(account, cx));
        let id = format!("nodes-who-{account}");
        let on = ticked.contains(&account);
        box_of(view, id, named.name, on, tick, ladder, theme)
    });
    each.collect()
}

fn lent_boxes(
    view: &Nodes,
    then: &Whom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<Stateful<Div>> {
    let each = view.may_be_lent_to().into_iter().map(|named| {
        let account = named.account;
        let tick = moves(None, cx, move |view, cx| view.tick_lent(account, cx));
        let id = format!("nodes-lent-{account}");
        let on = then.lent.contains(&account);
        box_of(view, id, named.name, on, tick, ladder, theme)
    });
    each.collect()
}

fn remove(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let out = computer.key.clone();
    let press = moves(None, cx, move |view, cx| view.take_out(out.clone(), cx));
    let seat = view.seat(computer);
    let press = button(
        "nodes-remove-yes",
        say!(remove),
        Kind::Danger,
        press,
        ladder,
        theme,
    )
    .enabled(seat.is_some())
    .busy(view.owned.is_busy());
    let cancel = cancels(
        "nodes-remove-no",
        "nodes-computer-remove",
        ladder,
        theme,
        cx,
    );
    let network = network(view);
    let asked = words::remove_asked(&read.name(&computer.key), &network);
    let then = seat.map(|seat| words::once_removed(seat, &network));
    let then = then.into_iter().flatten();
    design::section(theme)
        .child(head("nodes-remove-title", asked, ladder))
        .child(design::quiet(say!(what_runs_on_it_now), theme))
        .children(then.map(|line| design::quiet(line, theme)))
        .child(verbs([press.into_any_element(), cancel]))
        .children(refusal(view, &computer.key, false, ladder, theme))
}

fn asks(
    view: &Nodes,
    read: &Read,
    key: &[u8],
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let (taken, away) = (key.to_vec(), key.to_vec());
    let take = moves(None, cx, move |view, cx| {
        view.take_computer(taken.clone(), cx)
    });
    let away = moves(None, cx, move |view, cx| view.turn_away(away.clone(), cx));
    let sends = view.owned.is_busy();
    let take = button(
        "nodes-take",
        say!(make_it_mine),
        Kind::Primary,
        take,
        ladder,
        theme,
    );
    let away = button(
        "nodes-turn-away",
        say!(turn_it_away),
        Kind::Outline,
        away,
        ladder,
        theme,
    );
    let buttons = [take, away].map(|button| button.enabled(!sends).into_any_element());
    let day = words::added(read.day(key));
    let elsewhere = (!read.is_here(key)).then(|| {
        div()
            .id("nodes-asks-key")
            .p(design::space::MD)
            .bg(theme.surface)
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.secondary)
            .child(words::key(&short(key)))
    });
    let asked = match elsewhere {
        Some(_) => words::asks_you(&network(view)),
        None => words::asks_from_here(&network(view)),
    };
    named(read, key, false, day, one_page, ladder, theme)
        .child(design::quiet(asked, theme))
        .children(elsewhere)
        .child(design::quiet(say!(once_it_is_yours_you), theme))
        .child(verbs(buttons))
        .children(refusal(view, key, false, ladder, theme))
}
