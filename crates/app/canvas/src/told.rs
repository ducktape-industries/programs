//! What is said of a canvas in lines: what stands in it, what a draw did to it as its file has it
//! after, and what is wrong with it.
use std::collections::{BTreeMap, BTreeSet};

use canvas_document::document::Edit;
use grida::node::schema::{Node, NodeTrait};

use crate::edges::{Edges, HAIR};
use crate::parts;
use crate::seen::Seen;

const LINES: usize = 400;
/// How many things a line names, before it says how many more there are.
const NAMED: usize = 12;
/// How many letters of a name or of words a line has.
const LETTERS: usize = 80;

pub struct Told {
    /// The frame that was touched first.
    pub frame: Option<String>,
    pub stands: String,
    pub faults: Vec<String>,
}

fn short(words: &str) -> String {
    let words = words.replace('\n', " ");
    match words.char_indices().nth(LETTERS) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words,
    }
}

fn number(value: f32) -> String {
    format!("{}", (value * 10.).round() / 10. + 0.)
}

/// A node by its id, and by its name where that says more.
fn called(seen: &Seen, id: &str) -> String {
    let name = seen.name(id);
    match name.is_empty() || name == id {
        true => id.to_owned(),
        false => format!("{id} {name:?}"),
    }
}

fn listed(seen: &Seen, ids: &[String]) -> String {
    let named = ids.iter().take(NAMED).map(|id| called(seen, id));
    let named: Vec<String> = named.collect();
    let left = ids.len().saturating_sub(NAMED);
    let more = match left {
        0 => String::new(),
        left => format!(" and {left} more"),
    };
    format!("{}{more}", named.join(", "))
}

/// Where a node stands in what holds it.
fn place(seen: &Seen, id: &str) -> Option<Edges> {
    let edges = seen.edges(id)?;
    let holds = seen.parent(id).and_then(|parent| seen.edges(parent));
    Some(holds.map_or(edges, |holds| edges.from([holds.left, holds.top])))
}

fn size(edges: Edges) -> String {
    format!("{}x{}", number(edges.wide()), number(edges.high()))
}

fn kind(node: &Node) -> &'static str {
    match node {
        node if parts::is_a_picture(node) => "picture",
        Node::Container(_) => "box",
        Node::Tray(_) => "board",
        Node::Group(_) => "group",
        Node::TextSpan(_) | Node::AttributedText(_) => "text",
        Node::Image(_) => "picture",
        Node::Line(_) => "line",
        _ => "shape",
    }
}

/// One node: its id, its name, what it is, how large it is and where it stands in what holds it.
pub fn line(seen: &Seen, id: &str) -> String {
    let Some(node) = seen.node(id) else {
        return format!("{}: Grida doesn't read it", called(seen, id));
    };
    let words = seen.words(id);
    let is_dark = seen.is_on_dark(id);
    let icon = seen.icon(id);
    let traced = icon
        .as_ref()
        .and_then(|_| seen.node(seen.children(id).first()?));
    let what = match (&words, &icon) {
        (Some(words), _) => format!("text {:?}", words.said),
        (None, Some(icon)) => format!("icon {icon}"),
        (None, None) => kind(node).to_owned(),
    };
    let mut line = format!("{}: {what}", called(seen, id));
    if let Some(edges) = place(seen, id) {
        let at = [edges.left, edges.top].map(number).join(",");
        line += &format!(" {} at {at}", size(edges));
    }
    if let Some(words) = &words {
        line += &format!(", {}px", number(words.size));
        if words.weight != 400 {
            line += &format!(" {}", words.weight);
        }
        if words.lines > 1 {
            line += &format!(", {} lines", words.lines);
        }
        let is_wider = words.room.is_some_and(|room| room - words.long > HAIR);
        let has_spare_width = is_wider && words.lines == 1;
        if has_spare_width {
            line += &format!(", its words {} wide", number(words.long));
        }
    }
    let (fills, strokes) = match traced.unwrap_or(node) {
        Node::Vector(node) if icon.is_some() => (Some(&node.strokes), None),
        Node::Vector(node) => (Some(&node.fills), Some(&node.strokes)),
        Node::Container(node) => (Some(&node.fills), Some(&node.strokes)),
        Node::Rectangle(node) => (Some(&node.fills), Some(&node.strokes)),
        Node::TextSpan(node) => (Some(&node.fills), None),
        Node::AttributedText(node) => (Some(&node.fills), None),
        _ => (None, None),
    };
    if let Some(fill) = fills.and_then(parts::solid) {
        let first = match (&words, &icon) {
            (None, None) => "primary",
            _ => "foreground",
        };
        line += &format!(", {}", parts::said(fill, is_dark, first));
    }
    if let Some(border) = strokes.and_then(parts::solid) {
        line += &format!(", border {}", parts::said(border, is_dark, "border"));
    }
    if !node.active() {
        line += ", hidden";
    }
    line
}

/// What stands nearest to a node on each side, and how far away.
fn beside(seen: &Seen, id: &str) -> String {
    let Some(own) = seen.ink(id) else {
        return String::new();
    };
    let others = seen
        .beside(id)
        .iter()
        .filter(|other| *other != id && seen.is_shown(other));
    let others: Vec<(&String, Edges)> = others
        .filter_map(|other| Some((other, seen.ink(other)?)))
        .collect();
    let nearest = |of: &dyn Fn(Edges) -> Option<f32>, side: &str| {
        let near = others
            .iter()
            .filter_map(|(other, edges)| Some((of(*edges)?, *other)));
        let (apart, other) = near.min_by(|one, other| one.0.total_cmp(&other.0))?;
        Some(format!("{} {side} {}", number(apart), called(seen, other)))
    };
    let turned = own.turned();
    let sides = [
        nearest(
            &|edges| edges.is_above(own).then_some(own.top - edges.bottom),
            "under",
        ),
        nearest(
            &|edges| own.is_above(edges).then_some(edges.top - own.bottom),
            "over",
        ),
        nearest(
            &|edges| {
                edges
                    .turned()
                    .is_above(turned)
                    .then_some(own.left - edges.right)
            },
            "right of",
        ),
        nearest(
            &|edges| {
                turned
                    .is_above(edges.turned())
                    .then_some(edges.left - own.right)
            },
            "left of",
        ),
    ];
    let sides: Vec<String> = sides.into_iter().flatten().collect();
    match sides.is_empty() {
        true => String::new(),
        false => format!("; {}", sides.join(", ")),
    }
}

/// Whether a node is only what its icon is drawn by, which the icon's own line tells.
fn is_an_icons_line(seen: &Seen, id: &str) -> bool {
    seen.parent(id)
        .is_some_and(|holds| seen.icon(holds).is_some())
}

pub fn look(seen: &Seen, node: Option<&String>, deep: Option<u32>) -> Vec<String> {
    let mut lines = Vec::new();
    match node {
        Some(id) => {
            let within = seen.branch(id);
            let shown = within
                .iter()
                .filter(|(_, depth)| deep.is_none_or(|limit| *depth <= limit))
                .filter(|(id, _)| !is_an_icons_line(seen, id));
            for (id, depth) in shown {
                lines.push(format!(
                    "{}{}",
                    "  ".repeat(*depth as usize),
                    line(seen, id)
                ));
            }
            let within: Vec<String> = within.into_iter().map(|(id, _)| id).collect();
            let faults = faults(seen, &within).into_values();
            lines.extend(faults.map(|fault| format!("wrong: {fault}")));
        }
        None => {
            let frames = seen
                .document
                .scene_ids()
                .iter()
                .flat_map(|scene| seen.children(scene));
            lines.extend(frames.map(|id| line(seen, id)));
        }
    }
    lines
}

/// What is wrong with some nodes, by what tells one wrong from another.
fn faults(seen: &Seen, ids: &[String]) -> BTreeMap<String, String> {
    let mut faults = BTreeMap::new();
    for id in ids {
        if !seen.is_shown(id) {
            continue;
        }
        if let Some(words) = seen.words(id) {
            let said = short(&words.said);
            if words.shown < words.lines {
                let says = format!(
                    "{id} \"{said}\" shows {} of its {} lines",
                    words.shown, words.lines
                );
                faults.insert(format!("cut {id}"), says);
            }
            let past = words.room.map_or(0., |room| words.long - room);
            if past > HAIR {
                let says = format!("{id} \"{said}\" has a word {} wider than it", number(past));
                faults.insert(format!("wide {id}"), says);
            }
        }
        let holds = seen
            .parent(id)
            .filter(|holds| matches!(seen.node(holds), Some(Node::Container(_) | Node::Tray(_))));
        let holds = holds.and_then(|holds| Some((holds, seen.edges(holds)?)));
        if let (Some(own), Some((holds, of))) = (seen.ink(id), holds) {
            let sides = [
                ("left", of.left - own.left),
                ("top", of.top - own.top),
                ("right", own.right - of.right),
                ("bottom", own.bottom - of.bottom),
            ];
            for (side, past) in sides.into_iter().filter(|(_, past)| *past > 1.) {
                let says = format!(
                    "{} runs {} past the {side} edge of {}",
                    called(seen, id),
                    number(past),
                    called(seen, holds)
                );
                faults.insert(format!("past {side} {id}"), says);
            }
        }
    }
    faults
}

/// Which of `ids` lies over something beside it that neither holds.
fn overlaps(seen: &Seen, ids: &BTreeSet<&String>) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut by_place: BTreeMap<Option<&String>, Vec<&String>> = BTreeMap::new();
    for id in ids.iter().filter(|id| seen.has(id)) {
        let holds = seen.parent(id).or_else(|| seen.scene(id));
        by_place.entry(holds).or_default().push(id);
    }
    for ids in by_place.into_values() {
        let beside = ids.first().map_or(&[][..], |id| seen.beside(id));
        let shown = beside.iter().filter(|id| seen.is_shown(id));
        let stands: BTreeMap<&String, Edges> =
            shown.filter_map(|id| Some((id, seen.ink(id)?))).collect();
        for id in ids {
            let Some(own) = stands.get(id) else {
                continue;
            };
            for (other, edges) in stands.iter().filter(|(other, _)| **other != id) {
                let is_ground = own.has(*edges) || edges.has(*own);
                let Some([wide, high]) = own.over(*edges).filter(|_| !is_ground) else {
                    continue;
                };
                let (first, then) = match id < *other {
                    true => (id, *other),
                    false => (*other, id),
                };
                let says = format!(
                    "{} and {} lie over each other, {} by {}",
                    called(seen, first),
                    called(seen, then),
                    number(wide),
                    number(high)
                );
                found.insert(format!("over {first} {then}"), says);
            }
        }
    }
    found
}

fn way([x, y]: [f32; 2]) -> String {
    let along = |by: f32, more: &str, less: &str| match by {
        by if by > HAIR => Some(format!("{more} {}", number(by))),
        by if by < -HAIR => Some(format!("{less} {}", number(-by))),
        _ => None,
    };
    let ways = [along(x, "right", "left"), along(y, "down", "up")];
    let ways: Vec<String> = ways.into_iter().flatten().collect();
    ways.join(" and ")
}

/// What a canvas is after `edit` took it from what it was, `named` being the nodes that was said of. All
/// of it is read from the two documents, so a taken back edit is told as any other.
pub fn changed(was: &Seen, is: &Seen, edit: &Edit, named: &[String]) -> Told {
    let touched: BTreeSet<&String> = (edit.nodes.keys())
        .chain(named)
        .filter(|id| was.has(id) || is.has(id))
        .collect();
    let mut lines: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut moved: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut gone = Vec::new();
    for id in &touched {
        let id = *id;
        if !is.has(id) {
            let went_with_another = was.parent(id).is_some_and(|parent| !is.has(parent));
            if !went_with_another {
                gone.push(id.clone());
            }
            continue;
        }
        let is_new = !was.has(id);
        let came_with_another = is.parent(id).is_some_and(|parent| !was.has(parent));
        let is_told_with_parent = is_new && came_with_another;
        if is_told_with_parent {
            continue;
        }
        let (Some(before), Some(now)) = (place(was, id).filter(|_| !is_new), place(is, id)) else {
            whole(is, id, &mut lines);
            continue;
        };
        let by = [now.left - before.left, now.top - before.top];
        let has_moved = by.iter().any(|by| by.abs() > HAIR);
        let has_grown = size(before) != size(now);
        let tell_whole = named.contains(id) || !(has_moved || has_grown);
        if tell_whole {
            whole(is, id, &mut lines);
            continue;
        }
        if has_moved {
            let how = format!("moved {}", way(by));
            moved.entry(how).or_default().push(id.clone());
        }
        if has_grown {
            let how = format!("{} instead of {}", size(now), size(before));
            moved.entry(how).or_default().push(id.clone());
        }
    }
    let mut stands = Vec::new();
    for (root, lines) in lines {
        if is.has(&root) {
            stands.push(format!("in {}:", called(is, &root)));
        }
        stands.extend(lines);
    }
    stands.extend(
        moved
            .iter()
            .map(|(how, ids)| format!("{how}: {}", listed(is, ids))),
    );
    if !gone.is_empty() {
        stands.push(format!("gone: {}", listed(was, &gone)));
    }
    let more = stands.len().saturating_sub(LINES);
    stands.truncate(LINES);
    if more > 0 {
        stands.push(format!("and {more} lines more: look has them"));
    }
    let roots: BTreeSet<String> = (touched.iter())
        .flat_map(|id| [was, is].map(|seen| seen.root(id)))
        .collect();
    let wrong = |seen: &Seen| {
        let within = roots.iter().filter(|root| seen.has(root));
        let within: Vec<String> = within.flat_map(|root| seen.whole(root)).collect();
        let mut wrong = faults(seen, &within);
        wrong.extend(overlaps(seen, &touched));
        wrong
    };
    let (before, now) = (wrong(was), wrong(is));
    let faults = now
        .into_iter()
        .filter(|(which, _)| !before.contains_key(which));
    let first = named.iter().chain(touched.iter().copied());
    let first = first.map(|id| is.root(id)).find(|root| is.has(root));
    Told {
        frame: first,
        stands: stands.join("\n"),
        faults: faults.map(|(_, says)| says).collect(),
    }
}

/// A node as it stands now, with what stands in it where that is little.
fn whole(seen: &Seen, id: &str, lines: &mut BTreeMap<String, Vec<String>>) {
    let root = seen.root(id);
    let is_the_root = root == id;
    let lines = lines.entry(match is_the_root {
        true => String::new(),
        false => root,
    });
    let lines = lines.or_default();
    lines.push(format!("{}{}", line(seen, id), beside(seen, id)));
    let children = seen.children(id);
    if children.len() <= 4 {
        let children = children.iter().filter(|id| !is_an_icons_line(seen, id));
        lines.extend(children.map(|child| format!("  {}", line(seen, child))));
    }
}
