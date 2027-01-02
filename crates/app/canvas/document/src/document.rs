//! A canvas: its nodes by id, each as Grida's model holds it, the tree they stand in, its scenes and
//! the pictures its nodes show; and what one state of it became, told, laid over others' and taken
//! back. Every node stands in the tree, since a file keeps no other.
mod back;
mod laid;

use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::{Arc, LazyLock};

use grida::cg::prelude::{
    Alignment, BlendMode, CGColor, ImageFilters, ImagePaint, ImagePaintFit, Paint, Paints,
    ResourceRef,
};
use grida::math2::box_fit::BoxFit;
use grida::math2::transform::AffineTransform;
use grida::node::schema::{Node as Record, NodeTrait, Size};
use grida_editor::document::Guide;

use crate::fields::{Change, Fields};
use crate::file::Filed;
use crate::{Area, fields, file};

pub use back::{Back, Restored};
pub use laid::{Did, Edit};
pub(crate) use laid::{beside, come};

/// Each node's children by id in the order they are drawn, none for one that has none, and the
/// scenes under `SCENES`.
pub type Links = BTreeMap<String, Vec<String>>;

pub const SCENES: &str = "";

const FLAT: f32 = 3.;

/// Two are equal that show the same. Count the pictures their nodes name, not any held for undo:
/// another editor may have changed the image under a name without changing the node.
#[derive(Clone, Debug, Default)]
pub struct Document {
    pub nodes: BTreeMap<String, Node>,
    pub scenes: BTreeMap<String, Scene>,
    pub pictures: Pictures,
    /// How much its file has that Grida's model does not know, so that writing it would lose that.
    pub unknown: usize,
    pub(crate) tree: Arc<Links>,
    /// What of the file it was read from goes into its next one as it is.
    pub(crate) filed: Arc<Filed>,
}

/// A node, shared by every copy of its document and by the one read next.
#[derive(Clone, Debug)]
pub struct Node(Arc<Held>);

#[derive(Debug)]
pub struct Held {
    /// Decoded for whoever asks first: of a large canvas most nodes are only counted and named.
    record: LazyLock<Box<Record>, Decodes>,
    pub name: Option<String>,
    pub is_locked: bool,
}

type Decodes = Box<dyn FnOnce() -> Box<Record> + Send + Sync>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub name: String,
    /// The colour round its frames.
    pub ground: Option<CGColor>,
    pub guides: Vec<Guide>,
}

/// Pictures, by the name a node has for each.
pub type Pictures = BTreeMap<String, Picture>;

/// A picture's bytes, and the ending its file name has.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub ext: String,
    pub bytes: Arc<[u8]>,
}

/// A node that stands in a scene by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub scene: String,
}

impl Deref for Node {
    type Target = Held;

    fn deref(&self) -> &Held {
        &self.0
    }
}

impl Held {
    pub fn record(&self) -> &Record {
        &self.record
    }
}

impl PartialEq for Node {
    fn eq(&self, other: &Node) -> bool {
        self.is_the_same(other)
            || self.name == other.name
                && self.is_locked == other.is_locked
                && self.record().is(other.record())
    }
}

impl Node {
    pub fn of(record: Record, name: Option<String>, is_locked: bool) -> Node {
        let record = Box::new(record);
        Node::decoded_by(Box::new(|| record), name, is_locked)
    }

    pub(crate) fn decoded_by(decodes: Decodes, name: Option<String>, is_locked: bool) -> Node {
        Node(Arc::new(Held {
            record: LazyLock::new(decodes),
            name: name.filter(|name| !name.is_empty()),
            is_locked,
        }))
    }

    /// Whether they are one node that two documents share.
    fn is_the_same(&self, other: &Node) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The same for every document that shares the node, and no other's while one does.
    pub(crate) fn place(&self) -> *const Held {
        Arc::as_ptr(&self.0)
    }

    /// `now` once `change` was made, which took one node `from` what it was `to` what it is.
    fn changed(change: Change, now: &Node, from: &Node, to: &Node) -> Node {
        let is_as_it_was = change == Change::Made && now.is_the_same(from);
        if is_as_it_was {
            return to.clone();
        }
        let changed = Node::of(
            Fields::changed(change, now.record(), from.record(), to.record()),
            change.value(&now.name, &from.name, &to.name),
            change.value(&now.is_locked, &from.is_locked, &to.is_locked),
        );
        match changed == *now {
            true => now.clone(),
            false => changed,
        }
    }
}

impl Scene {
    fn changed(change: Change, now: &Scene, from: &Scene, to: &Scene) -> Scene {
        Scene {
            name: change.value(&now.name, &from.name, &to.name),
            ground: change.value(&now.ground, &from.ground, &to.ground),
            guides: change.value(&now.guides, &from.guides, &to.guides),
        }
    }
}

impl PartialEq for Document {
    fn eq(&self, other: &Document) -> bool {
        self.unknown == other.unknown
            && self.tree == other.tree
            && self.nodes == other.nodes
            && self.scenes == other.scenes
            && (self.pictures == other.pictures
                || self
                    .nodes
                    .values()
                    .flat_map(|node| file::named(node.record()))
                    .all(|name| self.pictures.get(name) == other.pictures.get(name)))
    }
}

impl Document {
    /// Files from other editors can use any id, including the ones we make ourselves.
    pub(crate) fn free_id(&self, mut id: String) -> String {
        while self.nodes.contains_key(&id) || self.scenes.contains_key(&id) {
            id.push('_');
        }
        id
    }

    /// A canvas with nothing on it but one scene.
    pub fn begun(id: &str, ground: CGColor) -> Document {
        let scene = Scene {
            name: id.to_owned(),
            ground: Some(ground),
            guides: Vec::new(),
        };
        Document {
            scenes: BTreeMap::from([(id.to_owned(), scene)]),
            tree: Arc::new(Links::from([(SCENES.to_owned(), vec![id.to_owned()])])),
            ..Document::default()
        }
    }

    pub fn links(&self) -> &Links {
        &self.tree
    }

    /// What stands in a node or a scene, in the order it is drawn.
    pub fn children(&self, id: &str) -> &[String] {
        self.tree.get(id).map_or(&[], Vec::as_slice)
    }

    pub fn scene_ids(&self) -> &[String] {
        self.children(SCENES)
    }

    /// Gives some nodes other children, or none.
    pub fn relink(&mut self, changed: impl IntoIterator<Item = (String, Option<Vec<String>>)>) {
        let mut changed = changed.into_iter().peekable();
        if changed.peek().is_none() {
            return;
        }
        let tree = Arc::make_mut(&mut self.tree);
        for (parent, children) in changed {
            match children.filter(|children| !children.is_empty()) {
                Some(children) => tree.insert(parent, children),
                None => tree.remove(&parent),
            };
        }
    }

    /// The picture of its own that a paint calls `image`.
    pub fn picture(&self, image: &ResourceRef) -> Option<&Picture> {
        self.pictures.get(file::picture_named(image))
    }

    /// Some of the nodes with all that stands in each, as a document of their own: they stand in
    /// its one scene, their corners where `roots` says.
    pub fn taken_out(&self, roots: &[(&str, [f32; 2])]) -> Document {
        let scene = self.free_id("taken out".to_owned());
        let mut out = Document {
            pictures: self.pictures.clone(),
            ..Document::default()
        };
        out.scenes.insert(scene.to_owned(), Scene::default());
        out.relink([(SCENES.to_owned(), Some(vec![scene.to_owned()]))]);
        let mut stand = Vec::new();
        for (root, corner) in roots {
            let mut unread = vec![*root];
            while let Some(id) = unread.pop() {
                if let Some(node) = self.nodes.get(id) {
                    out.nodes.insert(id.to_owned(), node.clone());
                    let children = self.children(id);
                    out.relink([(id.to_owned(), Some(children.to_vec()))]);
                    unread.extend(children.iter().map(String::as_str));
                }
            }
            if let Some(node) = out.nodes.get_mut(*root) {
                let mut record = node.record().clone();
                fields::put_corner(&mut record, *corner);
                *node = Node::of(record, node.name.clone(), node.is_locked);
                stand.push((*root).to_owned());
            }
        }
        out.relink([(scene, Some(stand))]);
        out
    }

    pub fn name(&self, id: &str) -> Option<String> {
        self.nodes.get(id)?.name.clone()
    }

    /// The words of a frame's texts, in the order they are drawn: one that is off shows none.
    pub fn words_on(&self, frame: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut unread = vec![frame];
        while let Some(id) = unread.pop() {
            let node = self.nodes.get(id);
            let Some(node) = node.filter(|node| node.record().active()) else {
                continue;
            };
            match node.record() {
                Record::TextSpan(text) => words.push(text.text.clone()),
                Record::AttributedText(text) => words.push(text.attributed_string.text.clone()),
                _ => {}
            }
            unread.extend(self.children(id).iter().rev().map(String::as_str));
        }
        words
    }

    pub fn frames(&self) -> Vec<Frame> {
        let scenes = self.scene_ids().iter();
        let frames = scenes.flat_map(|scene| {
            self.children(scene).iter().map(|id| Frame {
                id: id.clone(),
                name: self.name(id).unwrap_or_else(|| id.clone()),
                scene: scene.clone(),
            })
        });
        frames.collect()
    }

    /// Where a frame stands on the canvas, where its record says it: a text's words have to be
    /// measured, and an outline followed.
    pub fn frame_area(&self, id: &str) -> Option<Area> {
        let stands = |transform: &AffineTransform, size: &Size| {
            let is_turned = transform.matrix[1][0] != 0. || transform.matrix[0][0] != 1.;
            (!is_turned).then(|| Area {
                at: [transform.x(), transform.y()],
                size: [size.width, size.height],
            })
        };
        let (position, sides, turned) = match self.nodes.get(id)?.record() {
            Record::Container(node) => (&node.position, &node.layout_dimensions, node.rotation),
            Record::Tray(node) => (&node.position, &node.layout_dimensions, node.rotation),
            Record::Rectangle(node) => return stands(&node.transform, &node.size),
            Record::Ellipse(node) => return stands(&node.transform, &node.size),
            _ => return None,
        };
        if turned != 0. {
            return None;
        }
        let at = [position.x()?, position.y()?];
        let size = [sides.layout_target_width?, sides.layout_target_height?];
        Some(Area { at, size })
    }

    pub fn cover(&self) -> Option<String> {
        let frames = || {
            let scenes = self.scene_ids().iter();
            scenes.flat_map(|scene| self.children(scene))
        };
        let holds = |id: &&String| {
            let node = self.nodes.get(*id);
            let record = node.map(|node| node.record());
            matches!(record, Some(Record::Container(_) | Record::Tray(_)))
        };
        let is_a_screen = |id: &&String| {
            let ratio = self.frame_ratio(id);
            ratio.is_some_and(|ratio| (1. / FLAT..=FLAT).contains(&ratio))
        };
        let screen = frames().filter(holds).find(is_a_screen);
        let first = screen.or_else(|| frames().find(holds));
        first.or_else(|| frames().next()).cloned()
    }

    pub fn frame_ratio(&self, id: &str) -> Option<f32> {
        let [width, height] = self.frame_area(id)?.size;
        let ratio = width / height;
        (ratio.is_finite() & (ratio > 0.)).then_some(ratio)
    }
}

/// Puts a picture among `pictures`, and answers what a paint calls it.
pub fn keep_picture(pictures: &mut Pictures, ext: &str, bytes: &[u8]) -> ResourceRef {
    let mut name = format!("{:016x}", seahash::hash(bytes));
    while (pictures.get(&name)).is_some_and(|kept| &*kept.bytes != bytes) {
        name.push('_');
    }
    let picture = || Picture {
        ext: ext.to_owned(),
        bytes: Arc::from(bytes),
    };
    let called = file::picture_called(&name);
    pictures.entry(name).or_insert_with(picture);
    called
}

/// A picture its canvas has, over the whole of what it fills.
pub fn photo(picture: ResourceRef) -> Paints {
    Paints::new([Paint::Image(ImagePaint {
        active: true,
        image: picture,
        quarter_turns: 0,
        alignement: Alignment::CENTER,
        fit: ImagePaintFit::Fit(BoxFit::Cover),
        opacity: 1.,
        blend_mode: BlendMode::default(),
        filters: ImageFilters::default(),
    })])
}

/// What each node stands in, a scene in `SCENES`.
pub fn parents(links: &Links) -> BTreeMap<&str, &str> {
    let links = links.iter().flat_map(|(parent, children)| {
        let children = children.iter().map(String::as_str);
        children.map(|child| (child, parent.as_str()))
    });
    links.collect()
}

#[cfg(test)]
mod tests;
