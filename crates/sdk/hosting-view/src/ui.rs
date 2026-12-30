//! How a view draws an app's part on a node: what it asks for in plain words, where it runs, and
//! one button for each node of the reader's that can take it.
use halo_contract::{Capability, asks_to};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::{Answers, Hosted, Mine, Press, Row};

const SHOWN: usize = 3;

pub struct Shown<'a> {
    pub title: &'a str,
    pub running: bool,
    pub busy: bool,
    pub pressed: Option<&'a Press>,
    pub problem: Option<&'a str>,
    pub here: Option<&'a [u8]>,
}

fn if_allowed(grant: Capability) -> String {
    say!(grant_it_runs_without, grant = asks_to(grant))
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
        unnamed(&grants, &optional).then_some(say!(it_asks_for_something_this))
    }

    /// What its code could do beside its work, which it does without that too.
    pub fn offers(&self) -> impl Iterator<Item = String> {
        beyond(&self.optional, self.completed().optional).map(if_allowed)
    }

    pub fn asks(&self) -> Vec<String> {
        let kept = self.kept.clone().unwrap_or_default();
        let whole = self.completed();
        let rows = whole.kept.unwrap_or_default();
        let grants = beyond(&kept.grants, rows.grants).map(|grant| asks_to(grant).to_owned());
        let targets = beyond(&kept.targets, rows.targets).map(|target| writes_to(&target));
        let asks: Vec<String> = grants.chain(targets).chain(self.offers()).collect();
        let asks = match asks.is_empty() && !self.lacks.is_empty() {
            true => vec![say!(run_there).to_owned()],
            false => asks,
        };
        let undecided =
            (self.undecided.iter()).map(|_| say!(work_for_computers_owner_and).to_owned());
        asks.into_iter().chain(undecided).collect()
    }
}

fn writes_to(target: &str) -> String {
    say!(write_to_target_signed_as, target)
}

/// The reader's own computer by the fingerprint the app's card asks about it by, and anybody else's by its key, as
/// Nodes shows it.
pub fn called(node: &[u8], is_the_readers: bool) -> String {
    match is_the_readers {
        true => design::fingerprint(node),
        false => design::short_hex(&abi::hex(node)),
    }
}

fn named(node: &Mine, here: Option<&[u8]>, read: fn(&str) -> String) -> String {
    let key = read(&called(&node.key, true));
    match here == Some(node.key.as_slice()) {
        true => say!(key_this_apps_node, key),
        false => key,
    }
}

fn runs_on(hosted: &Hosted, here: Option<&[u8]>, read: fn(&str) -> String) -> String {
    if hosted.runs_on.is_empty() {
        return say!(no_node_yet_so_this).to_owned();
    }
    let name = |key: &Vec<u8>| match hosted.mine.iter().find(|node| node.key == *key) {
        Some(node) => say!(your_node_here, here = named(node, here, read)),
        None => read(&called(key, false)),
    };
    let shown: Vec<String> = hosted.runs_on.iter().take(SHOWN).map(name).collect();
    let rest = hosted.runs_on.len().saturating_sub(SHOWN);
    let shown = shown.join(", ");
    match (rest, hosted.more) {
        (_, true) => say!(shown_and_more, shown),
        (0, false) => shown,
        (rest, false) => say!(shown_and_rest_more, shown, rest),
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
        (true, _) => Some(say!(it_asks_for_something_this)),
        (false, true) => Some(say!(it_can_run_any_command)),
        (false, false) => None,
    }
}

fn unstarted(hosted: &Hosted) -> Option<&'static str> {
    let runs_on_mine = hosted.mine.iter().any(|node| node.slot.is_some());
    match (never_run(hosted), hosted.mine.is_empty()) {
        (Some(why), _) if !runs_on_mine => Some(why),
        (None, true) => Some(say!(you_own_no_node_here)),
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
            .child(say!(on_node)),
        div(),
    );
    let asks = hosted.asks.iter().map(|grant| asks_to(*grant).to_owned());
    let targets = hosted.targets.iter().map(|target| writes_to(target));
    let optional = hosted.optional.iter().map(|grant| if_allowed(*grant));
    let undecided =
        (hosted.undecided && !shown.running).then(|| say!(work_for_computers_owner_and).to_owned());
    let section = design::section(theme)
        .child(head)
        .child(design::quiet(say!(part_of_this_app_runs), theme))
        .children(
            (asks.chain(targets).chain(optional).chain(undecided))
                .map(|words| asked(words, ladder)),
        );
    if !shown.running {
        let later = match never_run(hosted) {
            None => say!(once_title_runs_here_you, title = shown.title),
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
    let which = |read: fn(&str) -> String| runs_on(hosted, shown.here, read);
    let runs = div().id("on-node-runs-on").child(which(str::to_owned));
    let runs = design::read_as(runs, which(design::spelled));
    let section = section.child(design::fact(say!(runs_on), runs, ladder, theme));
    let offered = |node: &&Mine| node.slot.is_some() || never_run(hosted).is_none();
    let nodes: Vec<&Mine> = hosted.mine.iter().filter(offered).collect();
    let is_alone = nodes.len() == 1;
    let nodes: Vec<Div> = (nodes.into_iter())
        .map(|node| node_row(node, is_alone, shown, ladder, theme, cx, press))
        .collect();
    section
        .children(unstarted(hosted).map(|why| design::quiet(why, theme)))
        .children(nodes)
        .children(problem)
}

/// What running an app on `node` asks its owner first, who has not said yes to it.
pub fn asks_first(node: &Mine) -> Option<String> {
    let asks = design::powers(&node.refuses);
    (!asks.is_empty()).then(|| say!(running_it_there_asks_you, asks))
}

/// Why an app cannot run on `node`, whatever its owner says.
pub fn barred(node: &Mine) -> Option<String> {
    (!node.computer_lacks.is_empty()).then(|| cannot(node))
}

fn cannot(node: &Mine) -> String {
    if !node.cannot.is_empty() {
        let whys = node.cannot.join(". ");
        let whys = whys.trim_end_matches('.');
        return say!(your_nodes_computer_cannot_run, whys);
    }
    let lacks = node.computer_lacks.iter().map(|grant| grant.as_str());
    let lacks = lacks.collect::<Vec<_>>().join(", ");
    say!(your_nodes_computer_does_not, lacks)
}

fn node_row<V: 'static>(
    node: &Mine,
    is_alone: bool,
    shown: &Shown<'_>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    press: fn(&mut V, Press, &mut Context<V>),
) -> Div {
    let hex = abi::hex(&node.key);
    let heard = named(node, shown.here, design::spelled);
    let which = div()
        .id(ElementId::Name(format!("on-node-named-{hex}").into()))
        .child(named(node, shown.here, str::to_owned));
    let which = design::read_as(which, heard.clone());
    let row = div().flex().flex_col().gap(design::space::SM);
    let (row, label, kind, does) = match (node.slot, barred(node)) {
        (Some(id), _) => {
            let for_whom = match &node.answers {
                Some(Answers::Named(others)) if others.is_empty() => {
                    Some(say!(only_you_may_use_it))
                }
                Some(Answers::ItsOwners { .. }) => Some(say!(you_and_all_your_agents)),
                Some(Answers::Named(_) | Answers::Anyone) | None => None,
            };
            let name = (!is_alone).then(|| design::fact(say!(your_node), which, ladder, theme));
            let row = row.children(name);
            let row = row.children(for_whom.map(|words| design::quiet(words, theme)));
            (
                row,
                say!(stop_running_it_on_your),
                Kind::Outline,
                Press::Stop(id),
            )
        }
        (None, None) => {
            let asks = asks_first(node).map(|asks| design::quiet(asks, theme));
            let name = design::fact(say!(your_node), which, ladder, theme);
            let row = row.child(name).children(asks);
            (
                row,
                say!(run_it_on_your_node),
                Kind::Primary,
                Press::Run(node.clone()),
            )
        }
        (None, Some(why)) => {
            return row
                .child(design::fact(say!(your_node), which, ladder, theme))
                .child(wrong(why, ladder, theme));
        }
    };
    let is_pressed = shown.pressed.is_some_and(|pressed| pressed.is_on(node));
    let pressed =
        cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| press(view, does.clone(), cx));
    let id = format!("on-node-{hex}");
    let button = design::button(ElementId::Name(id.into()), label, ladder, theme, pressed)
        .named(format!("{label}: {heard}"))
        .kind(kind)
        .enabled(!shown.busy)
        .busy(is_pressed);
    row.child(div().flex().child(button))
}
