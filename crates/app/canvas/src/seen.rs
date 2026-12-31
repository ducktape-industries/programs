//! A canvas read: what stands in what, by which name, and where each thing stands and how large it is
//! once Grida has laid its frame out. What is told of a canvas is told from here.
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ptr;
use std::rc::Rc;

use canvas_document::document::{Document, Edit, SCENES};
use canvas_document::layout::Layout;
use canvas_document::read;
use grida::cg::types::TextAlign;
use grida::node::schema::{Node, NodeId, NodeTrait};
use program::{Error, invalid, not_found};

use crate::edges::Edges;
use crate::{lines, parts};

pub struct Seen {
    pub document: Document,
    /// What each node stands in.
    up: Rc<HashMap<String, String>>,
    laid: RefCell<HashMap<String, Option<Rc<Layout>>>>,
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
        let up = held.flat_map(|(parent, ids)| ids.iter().map(|id| (id.clone(), parent.clone())));
        Seen {
            up: Rc::new(up.collect()),
            document,
            laid: RefCell::default(),
        }
    }

    /// The same canvas once `edit` made it `document`: a frame nothing of was changed stands as it
    /// did.
    pub fn with(&self, document: Document, edit: &Edit) -> Seen {
        let is_one_tree = ptr::eq(self.document.links(), document.links());
        let seen = match is_one_tree {
            true => Seen {
                up: Rc::clone(&self.up),
                document,
                laid: RefCell::default(),
            },
            false => Seen::of(document),
        };
        let parents = self.document.links().keys();
        let parents = parents.chain(seen.document.links().keys());
        let parents = parents.filter(|id| !is_one_tree && *id != SCENES);
        let reordered = parents.filter(|id| self.children(id) != seen.children(id));
        let changed: BTreeSet<String> = (edit.nodes.keys())
            .chain(reordered)
            .flat_map(|id| [self.root(id), seen.root(id)])
            .collect();
        let laid = self.laid.borrow();
        let still = laid.iter().filter(|(root, _)| !changed.contains(*root));
        let still = still.map(|(root, laid)| (root.clone(), laid.clone()));
        seen.laid.borrow_mut().extend(still);
        seen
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
        self.ancestors(id).last().unwrap_or(id).to_owned()
    }

    /// A node and all that stands in it, each before what is in it.
    pub fn whole(&self, id: &str) -> Vec<String> {
        self.branch(id).into_iter().map(|(id, _)| id).collect()
    }

    pub fn branch(&self, id: &str) -> Vec<(String, u32)> {
        let mut found = Vec::new();
        let mut stack = vec![(id, 0)];
        let mut known = BTreeSet::new();
        while let Some((id, depth)) = stack.pop() {
            if !known.insert(id) {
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
        let root = self.root(id);
        let laid = self.laid.borrow().get(&root).cloned();
        laid.unwrap_or_else(|| {
            let read = read::frame(&self.document, &root);
            let laid = read.and_then(Layout::of).map(Rc::new);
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
        self.document.nodes.get(id).map(|node| &node.record)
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

    /// The box a node takes up on the canvas.
    pub fn edges(&self, id: &str) -> Option<Edges> {
        Some(self.layout(id)?.bounds(id)?.into())
    }

    /// The same, of a text as far as its words go.
    pub fn ink(&self, id: &str) -> Option<Edges> {
        let edges = self.edges(id)?;
        let Some(words) = self.words(id) else {
            return Some(edges);
        };
        let is_turned = self.layout(id)?.origin(id).is_none();
        if is_turned {
            return Some(edges);
        }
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
        let within = match within {
            [] => self.document.scene_ids(),
            within => within,
        };
        let all = within.iter().flat_map(|id| self.whole(id));
        all.filter(|id| self.has(id) && self.document.name(id).as_deref() == Some(name))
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
