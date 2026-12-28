//! How a view draws an app's part on a node: what it asks for in plain words, where it runs, and
//! one button for each node of the reader's that can take it.
use halo_contract::{Capability, asks_to};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::{Answers, Hosted, Mine, Press, Row};

const SHOWN: usize = 3;
pub const ON_A_NODE: &str =
    "Part of an app runs on a node, one of the computers that hold this network.";
const LEAD: &str = "Part of this app runs on a node, one of the computers that hold this network. There it asks to:";
const NOWHERE: &str = "No node yet, so this part of it is not running.";
const NO_NODE: &str = "You own no node here. Whoever owns one can run it there.";
const COMMANDS: &str =
    "It can run any command on the computer it is on, so it is never opened to everyone from here.";
const UNNAMED: &str = "It asks for something this page is too old to name, so it is neither allowed nor run from here.";
const ONLY_YOU: &str =
    "Only you may use it there. The validators' vote opens it to everyone on this network.";
const YOURS: &str = "You and all your agents may use it there, and whoever you lend your computers to. The validators' vote opens it to everyone on this network.";

pub struct Shown<'a> {
    pub title: &'a str,
    pub running: bool,
    pub busy: bool,
    pub pressed: Option<&'a Press>,
    pub problem: Option<&'a str>,
    pub here: Option<&'a [u8]>,
}

fn if_allowed(grant: Capability) -> String {
    format!("{}, only where its owner also allows it", asks_to(grant))
}

fn beyond<T: PartialEq>(held: &[T], whole: Vec<T>) -> impl Iterator<Item = T> {
    whole.into_iter().filter(move |each| !held.contains(each))
}

impl Row {
    pub fn unnamed(&self) -> Option<&'static str> {
        let kept = self.kept.clone().unwrap_or_default().grants;
        let whole = self.completed();
        let grants: Vec<Capability> =
            beyond(&kept, whole.kept.unwrap_or_default().grants).collect();
        let optional: Vec<Capability> = beyond(&self.optional, whole.optional).collect();
        unnamed(&grants, &optional).then_some(UNNAMED)
    }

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

fn named(node: &Mine, here: Option<&[u8]>) -> String {
    match here == Some(node.key.as_slice()) {
        true => format!("{} · this app's node", short(&node.key)),
        false => short(&node.key),
    }
}

fn runs_on(hosted: &Hosted, here: Option<&[u8]>) -> String {
    if hosted.runs_on.is_empty() {
        return NOWHERE.to_owned();
    }
    let name = |key: &Vec<u8>| match hosted.mine.iter().find(|node| node.key == *key) {
        Some(node) => format!("Your node · {}", named(node, here)),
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

fn unnamed(asks: &[Capability], optional: &[Capability]) -> bool {
    let mut asked = asks.iter().chain(optional);
    asked.any(|grant| matches!(grant, Capability::Other(_)))
}

pub(crate) fn never_run(hosted: &Hosted) -> Option<&'static str> {
    match (
        unnamed(&hosted.asks, &hosted.optional),
        hosted.asks.contains(&Capability::Shell),
    ) {
        (true, _) => Some(UNNAMED),
        (false, true) => Some(COMMANDS),
        (false, false) => None,
    }
}

fn unstarted(hosted: &Hosted) -> Option<&'static str> {
    let runs_on_mine = hosted.mine.iter().any(|node| node.slot.is_some());
    match (never_run(hosted), hosted.mine.is_empty()) {
        (Some(why), _) if !runs_on_mine => Some(why),
        (None, true) => Some(NO_NODE),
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
            .id("on-a-node")
            .role(Role::Heading)
            .aria_level(2)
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
        let later = match never_run(hosted) {
            None => format!(
                "Once {} runs here, you choose the node it runs on.",
                shown.title
            ),
            Some(why) => why.to_owned(),
        };
        return section.child(design::quiet(later, theme));
    }
    let problem = shown.problem.map(|problem| {
        let said = wrong(problem.to_owned(), ladder, theme);
        design::alerted(said.id("on-node-problem"))
    });
    if !hosted.allowed {
        return section.children(problem);
    }
    let section = section.child(design::fact(
        "Runs on",
        runs_on(hosted, shown.here),
        ladder,
        theme,
    ));
    let offered = |node: &&Mine| node.slot.is_some() || never_run(hosted).is_none();
    let nodes: Vec<Div> = (hosted.mine.iter())
        .filter(offered)
        .map(|node| node_row(node, shown, ladder, theme, cx, press))
        .collect();
    section
        .children(unstarted(hosted).map(|why| design::quiet(why, theme)))
        .children(nodes)
        .children(problem)
}

fn opens(node: &Mine) -> Option<String> {
    let refused = node.refuses.iter();
    let refused = refused.map(|grant| asks_to(*grant).to_lowercase());
    let refused = refused.collect::<Vec<_>>().join(", ");
    (!refused.is_empty()).then(|| {
        format!(
            "Your node does not allow this app to {refused}. Running it there allows that, for every app on that node."
        )
    })
}

fn barred(node: &Mine) -> String {
    if !node.cannot.is_empty() {
        let whys = node.cannot.join(". ");
        let whys = whys.trim_end_matches('.');
        return format!(
            "Your node's computer cannot run it yet: {whys}. Once that is put right, start your node there again."
        );
    }
    let lacks = node.computer_lacks.iter().map(|grant| grant.as_str());
    let lacks = lacks.collect::<Vec<_>>().join(", ");
    format!(
        "Your node's computer does not accept what this app asks for. To run it there, add {lacks} to accepts in that computer's halo-node.toml and start it again."
    )
}

fn node_row<V: 'static>(
    node: &Mine,
    shown: &Shown<'_>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    press: fn(&mut V, Press, &mut Context<V>),
) -> Div {
    let which = named(node, shown.here);
    let row = div().flex().flex_col().gap(design::space::SM);
    let (row, label, kind, does) = match (node.slot, node.computer_lacks.is_empty()) {
        (Some(id), _) => {
            let for_whom = match &node.answers {
                Some(Answers::Named(others)) if others.is_empty() => Some(ONLY_YOU),
                Some(Answers::ItsOwners { .. }) => Some(YOURS),
                Some(Answers::Named(_) | Answers::Anyone) | None => None,
            };
            let row = row.children(for_whom.map(|words| design::quiet(words, theme)));
            (
                row,
                "Stop running it on your node",
                Kind::Outline,
                Press::Stop(id),
            )
        }
        (None, true) => {
            let opens = opens(node).map(|opens| design::quiet(opens, theme));
            let name = design::fact("Your node", which.clone(), ladder, theme);
            let row = row.child(name).children(opens);
            (
                row,
                "Run it on your node",
                Kind::Primary,
                Press::Run(node.clone()),
            )
        }
        (None, false) => {
            return row
                .child(design::fact("Your node", which, ladder, theme))
                .child(wrong(barred(node), ladder, theme));
        }
    };
    let is_pressed = shown.pressed.is_some_and(|pressed| pressed.is_on(node));
    let pressed =
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| press(view, does.clone(), cx));
    let id = format!("on-node-{}", abi::hex(&node.key));
    let button = design::button(ElementId::Name(id.into()), label, ladder, theme, pressed)
        .named(format!("{label}: {which}"))
        .kind(kind)
        .enabled(!shown.busy)
        .busy(is_pressed);
    row.child(div().flex().child(button))
}
