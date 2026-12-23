//! How a view draws an app's part on a node: what it asks for in plain words, where it runs, and
//! one button for each node of the reader's that can take it.
use halo_contract::Capability;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::{Hosted, Mine, Press, Row};

const SHOWN: usize = 3;
pub const ON_A_NODE: &str =
    "Part of an app runs on a node, one of the computers that hold this network.";
const LEAD: &str = "Part of this app runs on a node, one of the computers that hold this network. There it asks to:";
const NOWHERE: &str = "No node yet, so this part of it is not running.";
const NOT_ALLOWED: &str = "The validators' vote has not allowed it on a node here yet.";
const PARTLY_ALLOWED: &str = "The validators' vote has not allowed all of this here yet.";
const NO_NODE: &str = "You own no node here. Whoever owns one can run it there.";
const COMMANDS: &str =
    "It can run any command on the computer it is on, so it is never opened to everyone from here.";
const ONLY_YOU: &str =
    "Only you may use it there. The validators' vote opens it to everyone on this network.";

pub struct Shown<'a> {
    pub title: &'a str,
    pub running: bool,
    pub busy: bool,
    pub problem: Option<&'a str>,
}

pub fn asks_to(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => "Call out to the web",
        Capability::Secrets => "Keep its keys sealed on that node",
        Capability::Process => "Run commands in a sandbox there",
        Capability::Workdir => "Keep a folder of its own",
        Capability::Submit => "Write to the network, signed as that node",
        Capability::Lane => "Take connections from other computers",
        Capability::Shell => "Run any command as the person who opened the app there",
        Capability::Screen => "See the screen",
        Capability::Input => "Move the mouse and type",
    }
}

fn if_allowed(grant: Capability) -> String {
    format!("{}, only where its owner also allows it", asks_to(grant))
}

fn beyond<T: PartialEq>(held: &[T], whole: Vec<T>) -> impl Iterator<Item = T> {
    whole.into_iter().filter(move |each| !held.contains(each))
}

impl Row {
    pub fn asks(&self) -> Vec<String> {
        let kept = self.kept.clone().unwrap_or_default();
        let whole = self.completed();
        let rows = whole.kept.unwrap_or_default();
        let grants = beyond(&kept.grants, rows.grants).map(|grant| asks_to(grant).to_owned());
        let targets = beyond(&kept.targets, rows.targets)
            .map(|target| format!("Write to {target}, signed as that node"));
        let optional = beyond(&self.optional, whole.optional).map(if_allowed);
        let asks: Vec<String> = grants.chain(targets).chain(optional).collect();
        match asks.is_empty() && !self.lacks.is_empty() {
            true => vec!["Run there".to_owned()],
            false => asks,
        }
    }
}

pub fn short(node: &[u8]) -> String {
    abi::hex(node.get(..2).unwrap_or(node))
}

fn named(node: &Mine) -> String {
    match node.connected {
        true => format!("{} · this app's node", short(&node.key)),
        false => short(&node.key),
    }
}

fn runs_on(hosted: &Hosted) -> String {
    if hosted.runs_on.is_empty() {
        return NOWHERE.to_owned();
    }
    let name = |key: &Vec<u8>| match hosted.mine.iter().find(|node| node.key == *key) {
        Some(node) => format!("Your node · {}", named(node)),
        None => short(key),
    };
    let shown: Vec<String> = hosted.runs_on.iter().take(SHOWN).map(name).collect();
    let rest = hosted.runs_on.len().saturating_sub(SHOWN);
    let shown = shown.join(", ");
    match (rest, hosted.more) {
        (_, true) => format!("{shown} and more"),
        (0, false) => shown,
        (rest, false) => format!("{shown} and {} more", design::grouped(rest as u64)),
    }
}

fn startable(hosted: &Hosted) -> bool {
    !hosted.asks.contains(&Capability::Shell)
}

fn unstarted(hosted: &Hosted) -> Option<&'static str> {
    let runs_on_mine = hosted.mine.iter().any(|node| node.slot.is_some());
    match (startable(hosted), hosted.mine.is_empty()) {
        (false, _) if !runs_on_mine => Some(COMMANDS),
        (true, true) => Some(NO_NODE),
        _ => None,
    }
}

pub fn asked(words: String, ladder: &Ladder) -> Div {
    div()
        .flex()
        .gap(design::space::SM)
        .text_type(ladder.secondary)
        .child("·")
        .child(div().flex_1().min_w_0().child(words))
}

fn wrong(words: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(words.into())
}

pub fn section<V: 'static>(
    hosted: &Hosted,
    shown: &Shown<'_>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    press: fn(&mut V, Press, &mut Context<V>),
) -> Div {
    let head = design::section_bar(
        div()
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .child("On a node"),
        div(),
    );
    let asks = hosted.asks.iter().map(|grant| asks_to(*grant).to_owned());
    let optional = hosted.optional.iter().map(|grant| if_allowed(*grant));
    let section = design::section(theme)
        .child(head)
        .child(design::quiet(LEAD, theme))
        .children(asks.chain(optional).map(|words| asked(words, ladder)));
    if !shown.running {
        let later = match startable(hosted) {
            true => format!(
                "Once {} runs here, you choose the node it runs on.",
                shown.title
            ),
            false => COMMANDS.to_owned(),
        };
        return section.child(design::quiet(later, theme));
    }
    let section = section.children(allowing(hosted, shown, ladder, theme, cx, press));
    let problem = shown
        .problem
        .map(|problem| wrong(problem.to_owned(), ladder, theme));
    if !hosted.allowed {
        return section.children(problem);
    }
    let section = section.child(design::fact("Runs on", runs_on(hosted), ladder, theme));
    let offered = |node: &&Mine| node.slot.is_some() || startable(hosted);
    let nodes: Vec<Div> = (hosted.mine.iter())
        .filter(offered)
        .map(|node| node_row(node, shown, ladder, theme, cx, press))
        .collect();
    section
        .children(unstarted(hosted).map(|why| design::quiet(why, theme)))
        .children(nodes)
        .children(problem)
}

fn allowing<V: 'static>(
    hosted: &Hosted,
    shown: &Shown<'_>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    press: fn(&mut V, Press, &mut Context<V>),
) -> Option<Div> {
    let why = match (hosted.lacks.is_empty(), hosted.allowed) {
        (true, _) => return None,
        (false, true) => PARTLY_ALLOWED,
        (false, false) => NOT_ALLOWED,
    };
    let does = Press::Allow(hosted.lacks.clone());
    let pressed =
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| press(view, does.clone(), cx));
    let button = design::button("on-node-allow", "Allow it here", ladder, theme, pressed)
        .kind(Kind::Primary)
        .enabled(!shown.busy)
        .busy(shown.busy);
    let button = hosted.votes.then(|| div().flex().child(button));
    let said = div().flex().flex_col().gap(design::space::SM);
    Some(said.child(design::quiet(why, theme)).children(button))
}

fn node_row<V: 'static>(
    node: &Mine,
    shown: &Shown<'_>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    press: fn(&mut V, Press, &mut Context<V>),
) -> Div {
    let row = div().flex().flex_col().gap(design::space::SM);
    let (row, label, kind, does) = match (node.slot, node.refuses.is_empty()) {
        (Some(id), _) => {
            let only_you = node.only_you.then(|| design::quiet(ONLY_YOU, theme));
            let row = row.children(only_you);
            (
                row,
                "Stop running it on your node",
                Kind::Outline,
                Press::Stop(id),
            )
        }
        (None, true) => {
            let row = row.child(design::fact("Your node", named(node), ladder, theme));
            (
                row,
                "Run it on your node",
                Kind::Primary,
                Press::Run(node.clone()),
            )
        }
        (None, false) => {
            let refused = node
                .refuses
                .iter()
                .map(|grant| asks_to(*grant).to_lowercase());
            let refused = refused.collect::<Vec<_>>().join(", ");
            return row
                .child(design::fact("Your node", named(node), ladder, theme))
                .child(wrong(
                    format!("Your node does not allow this app to {refused}."),
                    ladder,
                    theme,
                ));
        }
    };
    let pressed =
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| press(view, does.clone(), cx));
    let id = format!("on-node-{}", abi::hex(&node.key));
    let button = design::button(ElementId::Name(id.into()), label, ladder, theme, pressed)
        .kind(kind)
        .enabled(!shown.busy)
        .busy(shown.busy);
    row.child(div().flex().child(button))
}
