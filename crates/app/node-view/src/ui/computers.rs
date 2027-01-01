//! The reader's own computers on screen: their rows in the list, the page of the line that adds one,
//! and one computer's page with what it runs and whom that answers, what it asks in its place, and the
//! one that asks to be the reader's.
use halo_contract::given::is_nothing;
use view::design::{Kind, Ladder, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Toggled};

use super::{limits, list, logs, parts, picking, taking};
use crate::computers::{Asked, Line, Read, Refused, Seat, Switch, short};
use crate::hosting::{Able, Answers, AtWork, Computer, Does, Says, Unsent, WorksFor};
use crate::whom::Whom;
use crate::{Nodes, Pick, words};

const COPY: &str = "nodes-line-copy";
const COPY_FOR_A_NAS: &str = "nodes-line-copy-nas";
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

/// Why the network refused what was asked of a computer by `switch`, or by a press that is none.
pub(super) fn refusal(
    view: &Nodes,
    key: &[u8],
    switch: Option<&Switch>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let stands = |refused: &&Refused| refused.key == key && refused.switch.as_ref() == switch;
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
    let word = match computer.on().count() {
        0 => say!(nothing_on_yet).to_owned(),
        runs => words::runs(runs),
    };
    let word = div().id(id).flex_none().child(word);
    word.text_color(theme.muted).into_any_element()
}

fn state_heard(key: &[u8], read: &Read) -> String {
    match (read.computers.of(key)).map(|computer| computer.on().count()) {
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
    if view.reader.account.is_none() {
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
    let runs = known_by_name.filter(|computer| computer.on().count() > 0);
    let (which, then) = match (read.is_here(&key), known_by_name) {
        (true, _) => (Some(say!(this_computer).to_owned()), words::joined(day)),
        (false, Some(_)) => (None, words::added(day)),
        (false, None) => (Some(words::key(&short(&key))), words::joined(day)),
    };
    let what_runs = runs.map(|computer| {
        let (switched, others): (Vec<_>, Vec<_>) =
            (computer.on()).partition(|does| does.works_for == WorksFor::Named);
        let titles = switched.iter().map(|does| does.title.clone()).collect();
        words::what_runs(titles, others.len())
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
            view.add_computer(cx);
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

/// The line as it is shown, how often it works, the press that copies it whole and the wait for its computer.
fn made(
    view: &Nodes,
    line: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> [AnyElement; 4] {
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
        design::quiet(say!(line_works_once_for_3_days), theme).into_any_element(),
        verbs([copy.into_any_element()]).into_any_element(),
        design::under_way("nodes-line-waiting", comes, theme).into_any_element(),
    ]
}

/// The same line for a computer whose person has no terminal there, only an app that runs containers.
fn on_a_nas(
    view: &Nodes,
    line: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let file = halo_contract::in_a_container(line);
    let copies = cx.listener(move |_: &mut Nodes, _: &ClickEvent, _, cx| {
        design::copies(file.clone(), COPY_FOR_A_NAS, |view| &mut view.answers, cx);
    });
    let copy = design::button(COPY_FOR_A_NAS, say!(copy_for_a_nas), ladder, theme, copies)
        .kind(Kind::Outline)
        .result(say!(copied), view.answers.of(COPY_FOR_A_NAS, cx));
    design::section(theme)
        .child(head("nodes-line-nas", say!(on_a_nas), ladder))
        .child(design::quiet(say!(nas_takes_a_project), theme))
        .child(verbs([copy.into_any_element()]))
}

pub(super) fn adding(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let network = network(view);
    let meeting = &view.owned.meeting;
    let names = parts::link_here(view, &[halo_role::link::MEET]);
    let told = (Some(network.as_str()), names);
    let elsewhere = meeting_view::ui::elsewhere(meeting, told, ladder, theme, cx);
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
            let instead = moves(Some(above), cx, Nodes::invite_full_node);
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
    let (line, asks, nearby, notes) = match &view.owned.line {
        Line::Ready(_) if view.signs_elsewhere() => {
            let words = say!(make_it_where_you_approve);
            let words = toned(
                "nodes-line-signed-elsewhere",
                words,
                theme.foreground,
                ladder,
            );
            let needs_none = needs_none.map(|words| design::section(theme).child(words));
            let lead = lead.child(design::announced(words));
            return page.child(lead).children(needs_none);
        }
        Line::Ready(prepared) if view.owned().is_some() => {
            let make = moves(None, cx, Nodes::make_line);
            let label = if is_full {
                say!(make_computers_invite)
            } else {
                say!(make_invite)
            };
            let button = design::button("nodes-line-make", label, ladder, theme, make)
                .kind(Kind::Primary)
                .enabled(view.seats.identity.program().is_some());
            let what = (!is_full).then(|| quiet(say!(invite_linux_or_mac)));
            let lead = lead
                .children(what)
                .child(quiet(words::whose_it_becomes(prepared.asks())))
                .child(verbs([button.into_any_element()]));
            let notes = needs_none.map(|words| design::section(theme).child(words));
            return page.child(lead).children(notes).children(instead);
        }
        Line::Made {
            line,
            asks,
            nearby,
            notes,
            ..
        } if view.owned().is_some() => (line.clone(), *asks, *nearby, notes),
        Line::NeedsServer(_) => {
            return page.child(lead.child(design::quiet(
                words::full_node_needs_a_server(network),
                theme,
            )));
        }
        Line::Refused { why, .. }
        | Line::Preparing {
            again: Some(why), ..
        }
        | Line::Making {
            again: Some(why), ..
        } => {
            let is_tried = !matches!(view.owned.line, Line::Refused { .. });
            let again = moves(None, cx, Nodes::try_line_again);
            let refused = no_line(why.clone(), is_tried, again, ladder, theme);
            let needs_none = needs_none.map(|words| design::section(theme).child(words));
            return page.child(lead.child(refused)).children(needs_none);
        }
        Line::Elsewhere => {
            let goes = say!(full_node_is_added_beside_a_validator);
            let goes = toned("nodes-line-elsewhere", goes, theme.foreground, ladder);
            return page.child(lead.child(design::announced(goes)));
        }
        Line::InTheApp => {
            let words = words::line_is_made_in_the_app(network);
            let words = toned("nodes-line-in-the-app", words, theme.foreground, ladder);
            let needs_none = needs_none.map(|words| design::section(theme).child(words));
            let lead = lead.child(design::announced(words));
            return page.child(lead).children(needs_none);
        }
        Line::None
        | Line::Waits
        | Line::Preparing { .. }
        | Line::Ready(_)
        | Line::Making { .. }
        | Line::Made { .. } => {
            let making = design::under_way("nodes-line-making", say!(making_line), theme);
            return page.child(lead.child(making));
        }
    };
    let paste = match is_full {
        true => say!(paste_this_line_on_computer_that),
        false => say!(open_terminal_on_computer_you),
    };
    let nearby = nearby.then(|| design::quiet(meeting_view::ui::nearby(Some(network)), theme));
    let on_a_nas = (!is_full).then(|| on_a_nas(view, &line, ladder, theme, cx));
    let lead = lead
        .child(quiet(paste))
        .children(nearby)
        .children(made(view, line, ladder, theme, cx))
        .children(notes.iter().map(|note| design::quiet(note.clone(), theme)));
    let notes = design::section(theme)
        .child(quiet(say!(nothing_runs_on_that_computer)))
        .child(quiet(words::whose_it_becomes(asks)))
        .children(needs_none);
    page.child(lead)
        .children(on_a_nas)
        .child(notes)
        .children(instead)
}

pub(super) fn adding_title(view: &Nodes) -> &'static str {
    match view.owned.line.is_full() {
        true => say!(add_full_node),
        false => say!(add_computer),
    }
}

pub(super) fn goes_on(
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

/// What stands where the reader's computers will, until they are read.
pub(super) fn unread(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    if let Loadable::Failed(refusal) = &*view.owned.read {
        let retry = moves(None, cx, |view, cx| view.read_computers(cx));
        let why = design::sentence(refusal);
        let refused = design::refused("nodes-computer", why, ladder, theme, retry);
        return refused.into_any_element();
    }
    let id = "nodes-computer-loading";
    let comes = design::coming(id, say!(reading_your_computers), ladder, theme);
    let comes = comes.head(design::Lead::Icon).facts(3);
    let comes = comes.rows(design::Lead::Nothing, 2).build();
    comes.into_any_element()
}

/// A computer of the reader's by its name, with its key where another goes by the same one.
pub(super) fn named_apart(read: &Read, key: &[u8], letters: fn(&str) -> String) -> String {
    let name = read.name(key);
    match read.shares_its_name(key) {
        true => format!("{name} · {}", letters(&short(key))),
        false => name,
    }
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
        if view.reader.account.is_none() {
            let not_yours = design::quiet(say!(this_computer_is_not_one), theme);
            return page.child(design::section(theme).child(not_yours));
        }
        return page.child(unread(view, ladder, theme, cx));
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
        .child(for_everyone(view, read, computer, ladder, theme, cx))
        .child(runs(view, read, computer, ladder, theme, cx))
        .children(logs::section(view, read, computer, ladder, theme, cx))
        .children(limits::section(view, read, computer, ladder, theme, cx))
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

/// The one switch that lets everyone in the network use every program on it.
fn for_everyone(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let key = computer.key.clone();
    let toggle = moves(None, cx, move |view, cx| {
        view.switch_for_everyone(key.clone(), cx)
    });
    let network = network(view);
    let title = words::anyone_can_use_it(&network);
    let is_open = computer.is_open;
    let control = design::switch(
        "nodes-everyone",
        title.clone(),
        view.reads_on(&computer.key, &Switch::Everyone, is_open),
        !view.owned.is_busy(),
        ladder,
        theme,
        toggle,
    );
    let row = design::setting_row(
        "nodes-everyone-row",
        title,
        words::whom_all_answer(is_open),
        control,
        ladder,
        theme,
    );
    let unsent = computer.unsent.as_ref().filter(|_| is_open);
    let waits = unsent.map(|unsent| {
        let words = words::unnamed_work_comes(&network);
        waits(view, read, computer, unsent, words, ladder, theme, cx)
    });
    let refused = refusal(view, &computer.key, Some(&Switch::Everyone), ladder, theme);
    design::section(theme)
        .child(row.border_b_0().pb_0())
        .children(waits)
        .children(refused)
}

/// What the network has yet to agree to, how far its vote is, and the press that asks for it where none is open.
#[allow(clippy::too_many_arguments)]
fn waits(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    unsent: &Unsent,
    words: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let agreed = unsent.vote.as_ref();
    let agreed = agreed.map(|(vote, needed)| vote_view::ui::agreed(vote.voters.len(), *needed));
    let may_ask = agreed.is_none() && read.computers.says != Says::Nobody;
    let words: Vec<String> = [words].into_iter().chain(agreed).collect();
    let words = design::quiet(words.join(" "), theme).flex_1().min_w_0();
    let ask = may_ask.then(|| {
        let key = computer.key.clone();
        let ask = moves(None, cx, move |view, cx| view.ask_for_work(key.clone(), cx));
        design::button("nodes-work-ask", say!(ask_for_it), ladder, theme, ask)
            .small()
            .enabled(!view.owned.is_busy())
    });
    div()
        .id("nodes-work-waits")
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(words)
        .children(ask)
}

/// What stands there or can by one press, what stood there until its switch was pressed, and in a fold what
/// gets there from a page of its own.
fn runs(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let has_a_row = |does: &Does| {
        let is_kept = view.owned.keeps_the_row_of(&does.program);
        is_kept || does.is_on() || does.works_for == WorksFor::Named
    };
    let rows = computer.does.iter().filter(|does| has_a_row(does));
    let rows = rows.enumerate();
    let rows = rows.map(|(index, does)| {
        let called = Called {
            title: does.title.clone(),
            says: does.says.clone(),
        };
        switched(view, read, computer, index, does, called, ladder, theme, cx)
    });
    let rows: Vec<Div> = rows.collect();
    let stands = |app: &&AtWork| computer.does(&app.program).is_some_and(has_a_row);
    let others: Vec<&AtWork> = (read.computers.others.iter())
        .filter(|app| !stands(app))
        .collect();
    let others = (!others.is_empty()).then(|| at_work(view, &others, ladder, theme, cx));
    let unsent = computer.unsent.as_ref().filter(|_| !computer.is_open);
    let waits = unsent.map(|unsent| {
        let each = unsent
            .programs
            .iter()
            .filter_map(|program| computer.does(program));
        let titles: Vec<String> = each.map(|does| does.title.clone()).collect();
        let words = words::unnamed_work_comes_for(&network(view), &titles);
        waits(view, read, computer, unsent, words, ladder, theme, cx)
    });
    design::section(theme)
        .child(head("nodes-computer-runs", say!(what_it_runs), ladder))
        .children(rows)
        .children(waits)
        .children(refusal(view, &computer.key, None, ladder, theme))
        .children(others)
}

fn at_work(
    view: &Nodes,
    others: &[&AtWork],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let is_open = view.owned.unfolds_the_others;
    let title = words::more_apps(others.len());
    let toggle = moves(None, cx, Nodes::fold_the_others);
    let held = is_open.then(|| {
        let apps = others.iter().map(|app| works(view, app, ladder, theme));
        let lead = design::quiet(say!(each_opens_where_it_runs), theme);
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
        opens: parts::link_here(view, &computers_view::runs_at(&app.program)),
    };
    app_line(line, ladder, theme)
}

/// A program by its name, with what is said of it on a computer.
pub(super) struct AppLine<'a> {
    pub(super) program: &'a str,
    pub(super) title: &'a str,
    pub(super) beside: Option<String>,
    pub(super) says: Vec<String>,
    pub(super) fails: Option<String>,
    /// The link its press follows.
    pub(super) opens: Option<String>,
}

pub(super) fn app_line(app: AppLine, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let link = app.opens;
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

/// What the row of a switch goes by and says: the program on a computer's page, the computer on a program's.
pub(super) struct Called {
    pub(super) title: String,
    pub(super) says: Option<String>,
}

/// The switch of a program on a computer, and once it is on whom it answers and what it can do there.
#[allow(clippy::too_many_arguments)]
pub(super) fn switched(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    index: usize,
    does: &Does,
    called: Called,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let (key, program) = (computer.key.clone(), does.program.clone());
    let toggle = moves(None, cx, move |view, cx| {
        view.switch(key.clone(), program.clone(), cx);
    });
    let is_on = does.is_on();
    let switch = Switch::Program(does.program.clone());
    let enabled = (is_on || does.able.is_enough()) && !view.owned.is_busy();
    let control = design::switch(
        ElementId::Name(format!("nodes-may-{index}").into()),
        called.title.clone(),
        view.reads_on(&computer.key, &switch, is_on),
        enabled,
        ladder,
        theme,
        toggle,
    );
    let can = is_on
        .then(|| words::can(&does.may(), &does.waits))
        .flatten();
    let (about, can) = match called.says {
        Some(says) => (says, can),
        None => (can.unwrap_or_default(), None),
    };
    let row = design::setting_row(
        ElementId::Name(format!("nodes-may-{index}-row").into()),
        called.title.clone(),
        about,
        control,
        ladder,
        theme,
    );
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row.border_b_0().pb_0())
        .children(whom(
            view,
            computer,
            does,
            index,
            &called.title,
            ladder,
            theme,
            cx,
        ))
        .children(why(read, computer, does, index, ladder, theme))
        .children(can.map(|can| design::quiet(can, theme)))
        .children(more(view, computer, does, &called.title, ladder, theme, cx))
        .children(refusal(view, &computer.key, Some(&switch), ladder, theme))
}

/// What a program that stands there asks for beside what it may do, as after an update, and the yes to it.
fn more(
    view: &Nodes,
    computer: &Computer,
    does: &Does,
    title: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let asks_nothing = !does.is_on() || is_nothing(&does.asks.gives);
    if asks_nothing {
        return None;
    }
    let (key, program) = (computer.key.clone(), does.program.clone());
    let lets = moves(None, cx, move |view, cx| {
        view.lets(key.clone(), program.clone(), cx)
    });
    let id = ElementId::Name(format!("nodes-more-{}", does.program).into());
    let lets = design::button(id, say!(let_it), ladder, theme, lets)
        .small()
        .named(format!("{}: {title}", say!(let_it)))
        .enabled(!view.owned.is_busy());
    let words = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .child(words::asks_for_more(&does.asks.gives, does.is_kept_back));
    let line = div().flex().items_center().gap(design::space::SM);
    Some(line.child(words).child(lets))
}

/// Whom it answers there, with the press that changes it where the computer itself does not say so.
#[allow(clippy::too_many_arguments)]
fn whom(
    view: &Nodes,
    computer: &Computer,
    does: &Does,
    index: usize,
    title: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let slot = (does.slot()).filter(|_| does.works_for != WorksFor::Unasked)?;
    let words = match &slot.answers {
        Answers::Everyone => words::answers_everyone(&network(view)),
        Answers::Named { its_owner, others } => words::answers(*its_owner, called(view, others)),
    };
    let words = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .child(words);
    let may_change = does.works_for == WorksFor::Named && !computer.is_open;
    let changes = may_change.then(|| {
        let (key, asked) = (computer.key.clone(), does.clone());
        let change = moves(Some("nodes-who-save"), cx, move |view, cx| {
            view.ask_who(&key, &asked, cx)
        });
        let id = ElementId::Name(format!("nodes-may-{index}-change").into());
        design::button(id, say!(change), ladder, theme, change)
            .kind(Kind::Quiet)
            .small()
            .named(format!("{}: {title}", say!(change)))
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
    let fails = does.slot().and_then(|slot| slot.fails.as_deref());
    let (words, color) = match (fails, &does.able) {
        (Some(why), _) => (words::fails(why), theme.warning),
        (None, Able::Yes) => return None,
        (None, Able::Partly(whys)) => {
            let name = read.name(&computer.key);
            (words::can_in_part(&name, whys), theme.muted)
        }
        (None, Able::No { whys, unsaid }) => {
            let name = read.name(&computer.key);
            let here = read.is_here(&computer.key);
            (words::cannot(&name, whys, unsaid, here), theme.warning)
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
    let title = words::who_may(&does.title, &read.name(key));
    let can = words::can_for_each(&does.may());
    let everyone = moves(None, cx, |view, cx| view.tick_everyone(cx));
    let anyone = words::anyone_in(&network(view));
    let anyone = box_of(
        view,
        "nodes-who-everyone".to_owned(),
        anyone,
        then.is_everyone,
        everyone,
        ladder,
        theme,
    );
    let named = (!then.is_everyone).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .children(named_boxes(view, does, then, ladder, theme, cx))
            .child(picking::picks(view, ladder, theme, cx))
            .child(design::quiet(say!(agent_you_leave_out_asks), theme))
    });
    let section = design::section(theme)
        .child(head("nodes-who-title", title, ladder))
        .children(can.map(|can| design::quiet(can, theme)))
        .child(anyone)
        .children(named);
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
        .children(refusal(view, key, None, ladder, theme))
}

fn named_boxes(
    view: &Nodes,
    does: &Does,
    then: &Whom,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<Stateful<Div>> {
    let each = view.may_be_named(does).into_iter().map(|named| {
        let account = named.account;
        let tick = moves(None, cx, move |view, cx| view.tick(account, cx));
        let id = format!("nodes-who-{account}");
        let on = then.named.contains(&account);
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
        .children(refusal(view, &computer.key, None, ladder, theme))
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
        .children(refusal(view, key, None, ladder, theme))
}
