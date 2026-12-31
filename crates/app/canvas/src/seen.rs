//! A canvas read: what stands in what, by which name, and where each thing stands and how large it is
//! once Grida has laid its frame out. What is told of a canvas is told from here.
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use canvas_document::Area;
use canvas_document::document::{Did, Document, SCENES};
use canvas_document::layout::Layout;
use canvas_document::read;
use grida::cg::types::TextAlign;
use grida::node::schema::{Node, NodeId, NodeTrait};
use program::{Error, invalid, not_found};

use crate::edges::Edges;
use crate::{lines, parts};

#[derive(Clone)]
pub struct Seen {
    pub document: Document,
    /// What each node stands in.
    up: Rc<HashMap<String, String>>,
    /// The frame each node asked about stands in.
    roots: RefCell<HashMap<String, String>>,
    laid: RefCell<HashMap<String, Option<Rc<Laid>>>>,
}

/// A frame laid out, and how far the words of its texts go: they are measured once, however many
/// others each is compared with.
struct Laid {
    layout: Rc<Layout>,
    ink: RefCell<HashMap<String, Option<Edges>>>,
}

/// The words of a text as they stand.
pub struct Words {
    pub said: String,
    /// How many of its lines are seen, and how many there are.
    pub shown: usize,
    pub lines: usize,
    /// How long the longest line is, and how much room it has where the text has a width.
    pub long: f32,
    pub room: Option<f32>,
    pub align: TextAlign,
    pub size: f32,
    pub weight: u32,
}

impl Seen {
    pub fn of(document: Document) -> Seen {
        let held = document.links().iter();
        let held = held.filter(|(parent, _)| *parent != SCENES);
        let held = held.flat_map(|(parent, ids)| ids.iter().map(|id| (id.clone(), parent.clone())));
        let mut up = HashMap::with_capacity(document.nodes.len());
        up.extend(held);
        Seen {
            up: Rc::new(up),
            document,
            roots: RefCell::default(),
            laid: RefCell::default(),
        }
    }

    /// Has the canvas be what `did` made of it. A frame nothing of was changed stands as it did.
    pub fn does(&mut self, did: &Did) {
        let touched = || did.nodes.keys().chain(did.links.keys());
        let mut changed: BTreeSet<String> = touched().map(|id| self.root(id)).collect();
        self.document.does(did);
        let links = did.links.iter().filter(|(parent, _)| *parent != SCENES);
        let up = match did.links.is_empty() {
            true => None,
            false => Some(Rc::make_mut(&mut self.up)),
        };
        if let Some(up) = up {
            self.roots.get_mut().clear();
            for (parent, [was, _]) in links.clone() {
                for id in was.iter().flatten() {
                    if up.get(id) == Some(parent) {
                        up.remove(id);
                    }
                }
            }
            for (parent, [_, is]) in links {
                up.extend(is.iter().flatten().map(|id| (id.clone(), parent.clone())));
            }
        }
        changed.extend(touched().map(|id| self.root(id)));
        self.laid
            .get_mut()
            .retain(|root, _| !changed.contains(root));
    }

    pub fn has(&self, id: &str) -> bool {
        self.document.nodes.contains_key(id) && self.up.contains_key(id)
    }

    pub fn children(&self, id: &str) -> &[String] {
        self.document.children(id)
    }

    /// The scene a node stands in, or the node itself.
    pub fn scene(&self, id: &str) -> Option<&String> {
        let root = self.root(id);
        let scene = self.up.get(&root).unwrap_or(&root);
        let scene = self.document.scenes.get_key_value(scene);
        scene.map(|(id, _)| id)
    }

    /// What a node stands in; none for one that stands on the canvas itself.
    pub fn parent(&self, id: &str) -> Option<&String> {
        let parent = self.up.get(id)?;
        (!self.document.scenes.contains_key(parent)).then_some(parent)
    }

    /// Those that stand beside each other in a node, or on the canvas where there is none.
    pub fn beside(&self, id: &str) -> &[String] {
        self.up.get(id).map_or(&[], |parent| self.children(parent))
    }

    pub fn ancestors<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a str> {
        std::iter::successors(Some(id), |id| self.parent(id).map(String::as_str))
            .take(self.up.len() + 1)
    }

    pub fn root(&self, id: &str) -> String {
        let known = self.roots.borrow().get(id).cloned();
        known.unwrap_or_else(|| {
            let root = self.ancestors(id).last().unwrap_or(id).to_owned();
            let mut roots = self.roots.borrow_mut();
            roots.insert(id.to_owned(), root.clone());
            root
        })
    }

    /// A node and all that stands in it, each before what is in it.
    pub fn whole(&self, id: &str) -> Vec<String> {
        self.branch(id).into_iter().map(|(id, _)| id).collect()
    }

    pub fn branch(&self, id: &str) -> Vec<(String, u32)> {
        self.walk(id, |_| true)
    }

    /// Those of them that are shown: what is hidden hides all that stands in it.
    pub fn shown(&self, id: &str) -> Vec<String> {
        if !self.is_shown(id) {
            return Vec::new();
        }
        let is_active = |id: &str| self.node(id).is_some_and(NodeTrait::active);
        let shown = self.walk(id, is_active).into_iter();
        shown.map(|(id, _)| id).collect()
    }

    fn walk(&self, id: &str, goes: impl Fn(&str) -> bool) -> Vec<(String, u32)> {
        let mut found = Vec::new();
        let mut stack = vec![(id, 0)];
        let mut known = BTreeSet::new();
        while let Some((id, depth)) = stack.pop() {
            if !goes(id) || !known.insert(id) {
                continue;
            }
            found.push((id.to_owned(), depth));
            let children = self.children(id).iter().rev();
            stack.extend(children.map(|child| (child.as_str(), depth + 1)));
        }
        found
    }

    pub fn is_in(&self, id: &str, of: &str) -> bool {
        self.ancestors(id).any(|node| node == of)
    }

    pub fn name(&self, id: &str) -> String {
        self.document.name(id).unwrap_or_else(|| id.to_owned())
    }

    /// The frame a node stands in, laid out.
    pub fn layout(&self, id: &str) -> Option<Rc<Layout>> {
        Some(Rc::clone(&self.laid(id)?.layout))
    }

    fn laid(&self, id: &str) -> Option<Rc<Laid>> {
        let root = self.root(id);
        let laid = self.laid.borrow().get(&root).cloned();
        laid.unwrap_or_else(|| {
            let read = read::frame(&self.document, &root);
            let laid = read.and_then(Layout::of).map(|layout| {
                Rc::new(Laid {
                    layout: Rc::new(layout),
                    ink: RefCell::default(),
                })
            });
            self.laid.borrow_mut().insert(root, laid.clone());
            laid
        })
    }

    fn found(&self, id: &str) -> Option<(Rc<Layout>, NodeId)> {
        let layout = self.layout(id)?;
        let at = *layout.by_name.get(id)?;
        Some((layout, at))
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.document.nodes.get(id).map(|node| node.record())
    }

    /// The icon a node is, by Lucide's name for it: a square that shows nothing but its lines.
    pub fn icon(&self, id: &str) -> Option<String> {
        let [traced] = self.children(id) else {
            return None;
        };
        let name = self
            .document
            .name(traced)
            .filter(|name| lines::is_an_icon(name))?;
        let is_a_square = match self.node(id)? {
            Node::Container(node) => node.fills.is_empty() && node.strokes.is_empty(),
            _ => false,
        };
        let is_traced = matches!(self.node(traced)?, Node::Vector(_));
        (is_a_square && is_traced).then_some(name)
    }

    /// Whether a node stands on something dark, a screen on its own ground.
    pub fn is_on_dark(&self, id: &str) -> bool {
        let holds = self.parent(id).map_or(id, String::as_str);
        self.is_dark(Some(holds), self.scene(id).map_or("", String::as_str))
    }

    /// The colour that what stands in a node stands on.
    pub fn is_dark(&self, holds: Option<&str>, scene: &str) -> bool {
        let scene = self.document.scenes.get(scene);
        let under = scene.and_then(|scene| scene.ground);
        let under = under.is_some_and(parts::is_dark);
        let mut inward: Vec<&str> = holds
            .into_iter()
            .flat_map(|id| self.ancestors(id))
            .collect();
        inward.reverse();
        let fills = inward.into_iter().enumerate().filter_map(|(depth, id)| {
            let fill = self.node(id).and_then(parts::ground)?;
            Some((depth, fill))
        });
        fills.fold(under, |is_dark, (depth, fill)| {
            let is_button = depth > 0 && parts::said(fill, is_dark, "primary") == "primary";
            match is_button {
                true => is_dark,
                false => parts::is_dark(fill),
            }
        })
    }

    pub fn is_shown(&self, id: &str) -> bool {
        self.ancestors(id)
            .all(|id| self.node(id).is_some_and(NodeTrait::active))
    }

    /// The box a node takes up on the canvas. What stands on the canvas itself most often says it in
    /// its record, and no screen is laid out only to be listed, or to have another put beside it.
    pub fn edges(&self, id: &str) -> Option<Edges> {
        let stands_by_itself = self.parent(id).is_none() && self.has(id);
        let area = stands_by_itself.then(|| self.document.frame_area(id));
        match area.flatten() {
            Some(Area { at, size }) => Some(Edges {
                left: at[0],
                top: at[1],
                right: at[0] + size[0],
                bottom: at[1] + size[1],
            }),
            None => Some(self.layout(id)?.bounds(id)?.into()),
        }
    }

    /// The same, of a text as far as its words go.
    pub fn ink(&self, id: &str) -> Option<Edges> {
        let is_a_text = matches!(self.node(id)?, Node::TextSpan(_) | Node::AttributedText(_));
        if !is_a_text {
            return self.edges(id);
        }
        let laid = self.laid(id)?;
        let known = laid.ink.borrow().get(id).copied();
        known.unwrap_or_else(|| {
            let ink = self.measured(id, &laid.layout);
            laid.ink.borrow_mut().insert(id.to_owned(), ink);
            ink
        })
    }

    fn measured(&self, id: &str, layout: &Layout) -> Option<Edges> {
        let edges: Edges = layout.bounds(id)?.into();
        let is_turned = layout.origin(id).is_none();
        let Some(words) = self.words(id).filter(|_| !is_turned) else {
            return Some(edges);
        };
        let spare = edges.wide() - words.long;
        let (left, right) = match words.align {
            TextAlign::Left | TextAlign::Justify => (0., spare),
            TextAlign::Right => (spare, 0.),
            TextAlign::Center => (spare / 2., spare / 2.),
        };
        Some(Edges {
            left: edges.left + left,
            right: edges.right - right,
            ..edges
        })
    }

    pub fn words(&self, id: &str) -> Option<Words> {
        let (said, style, align, room) = match self.node(id)? {
            Node::TextSpan(text) => (&text.text, &text.text_style, text.text_align, text.width),
            Node::AttributedText(text) => (
                &text.attributed_string.text,
                &text.default_style,
                text.text_align,
                text.width,
            ),
            _ => return None,
        };
        let (layout, at) = self.found(id)?;
        let lines = layout.lines(at)?;
        let shown = lines.long.iter().take(lines.count);
        Some(Words {
            said: said.clone(),
            shown: lines.count,
            lines: lines.long.len(),
            long: shown.copied().fold(0., f32::max),
            room,
            align,
            size: style.font_size,
            weight: style.font_weight.0,
        })
    }

    /// The node someone means by its id, or by its name where that says which. One that holds all the
    /// others so named is meant, as a button named like its words is.
    pub fn find(&self, said: &str, within: &[String]) -> Result<String, Error> {
        let is_there = |id: &str| {
            let is_within = within.iter().any(|of| self.is_in(id, of));
            self.has(id) && (within.is_empty() || is_within)
        };
        if is_there(said) {
            return Ok(said.to_owned());
        }
        let named = self.named(said, within);
        let outermost = named
            .iter()
            .find(|id| named.iter().all(|other| self.is_in(other, id)));
        match (outermost, named.is_empty()) {
            (Some(id), _) => Ok(id.clone()),
            (None, true) => Err(self.unknown(said, within)),
            (None, false) => {
                let which = |id: &String| format!("{id} in {}", self.name(&self.root(id)));
                let which: Vec<String> = named.iter().take(12).map(which).collect();
                Err(invalid(format!(
                    "{} nodes are named \"{said}\": say which by its id ({})",
                    named.len(),
                    which.join(", ")
                )))
            }
        }
    }

    pub fn named(&self, name: &str, within: &[String]) -> Vec<String> {
        let is_within = |id: &str| within.is_empty() || within.iter().any(|of| self.is_in(id, of));
        let nodes = self.document.nodes.iter();
        let named = nodes.filter(|(_, node)| node.name.as_deref() == Some(name));
        let named = named.map(|(id, _)| id);
        named
            .filter(|id| self.has(id) && is_within(id))
            .cloned()
            .collect()
    }

    fn unknown(&self, said: &str, within: &[String]) -> Error {
        let elsewhere = match self.has(said) {
            true => vec![said.to_owned()],
            false => self.named(said, &[]),
        };
        let place = match within {
            [] => "this canvas".to_owned(),
            within => within.join(", "),
        };
        let elsewhere = elsewhere.first().map(|id| {
            let root = self.root(id);
            format!(
                " It stands in {root} (\"{}\"): name that in frames.",
                self.name(&root)
            )
        });
        let hint = elsewhere
            .unwrap_or_else(|| " Ask look for what is there, each with its id.".to_owned());
        not_found(format!(
            "no node of {place} has the id or the name \"{said}\".{hint}"
        ))
    }
}
