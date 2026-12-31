//! What is edited here, told from the document it is edited in: which nodes Grida's editor touched,
//! what each says now beside what the document says of it, and what others saved meanwhile put into
//! the editor in turn.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use grida::math2::vector2::Axis;
use grida_editor::document::{Fragment, Guide, Id, Mutation, WorkingCopy};
use grida_editor::editor::{Editor, Recording};
use grida_editor::history::Origin;
use serde_json::{Map, Value, json};

use crate::document::{self, Document, DocumentDiff, Drawn};
use crate::drawing::{read, write};

/// What was edited since the document was last told.
#[derive(Default)]
struct Touched {
    nodes: BTreeSet<Id>,
    /// The nodes whose children are others, or in another order; none is the scene.
    parents: BTreeSet<Option<Id>>,
    scene: bool,
}

/// A document as it is edited here.
pub struct Changes {
    draft: Document,
    scene: String,
    touched: Rc<RefCell<Touched>>,
    names: Names,
    /// What was removed here, whole, for an undo to bring back what Grida's model does not know.
    gone: HashMap<String, document::Node>,
    /// The children each node has and had here, in their order, those of the removed ones too.
    links: document::Links,
    /// What the document has and the editor is not shown, since Grida does not read it.
    unseen: HashSet<String>,
}

/// Which node of the document each of the editor's is. The editor counts what is made in it, and
/// knows no more of the document than the scene it is shown, so an id says by its form where its
/// node came from: one made here has the form of a count, and one of the document's never has.
#[derive(Default)]
struct Names {
    /// What the document calls the nodes made here.
    by_id: HashMap<Id, String>,
    by_name: HashMap<String, Id>,
    /// What tells this editor's names from every other's.
    stem: Option<String>,
}

/// What begins the id of a node put down from the clipboard.
const PASTED: &str = "pasted:";

/// What begins the id of a node the document itself calls by a count.
const DOCUMENTS: &str = "document:";

/// Whether an id is of the form a node made here goes by: Grida's own are a letter and a count.
fn is_made_here(id: &str) -> bool {
    let mut signs = id.chars();
    let is_a_count = signs.next().is_some_and(|sign| sign.is_ascii_lowercase())
        && !signs.as_str().is_empty()
        && signs.all(|sign| sign.is_ascii_digit());
    is_a_count || id.starts_with(PASTED)
}

/// The id a node of the document goes by in the editor: its own name, wherever that has not the form
/// of what is made here.
pub fn given(name: &str) -> Id {
    match is_made_here(name) || name.starts_with(DOCUMENTS) {
        true => format!("{DOCUMENTS}{name}"),
        false => name.to_owned(),
    }
}

impl Names {
    /// The document's name for a node, a new one for a node made here that has none yet.
    fn of(&mut self, id: &Id, stem: &str) -> String {
        match is_made_here(id) {
            true => self.made(id, stem),
            false => self.known(id),
        }
    }

    fn known(&self, id: &Id) -> String {
        let given = || id.strip_prefix(DOCUMENTS).unwrap_or(id).to_owned();
        self.by_id.get(id).cloned().unwrap_or_else(given)
    }

    fn id(&self, name: &str) -> Id {
        (self.by_name.get(name)).map_or_else(|| given(name), Id::clone)
    }

    fn made(&mut self, id: &Id, stem: &str) -> String {
        let count = self.by_id.len() + 1;
        let name = (self.by_id.entry(id.clone())).or_insert_with(|| format!("{stem}-{count}"));
        self.by_name.insert(name.clone(), id.clone());
        name.clone()
    }
}

impl Touched {
    fn hears(&mut self, mutations: &[Mutation]) {
        for mutation in mutations {
            match mutation {
                Mutation::Insert {
                    parent, fragment, ..
                } => {
                    self.parents.insert(parent.clone());
                    self.stands(fragment);
                }
                Mutation::Remove { id } | Mutation::Patch { id, .. } => {
                    self.nodes.insert(id.clone());
                }
                Mutation::Move { parent, .. } => {
                    self.parents.insert(parent.clone());
                }
                Mutation::GuideInsert { .. }
                | Mutation::GuideRemove { .. }
                | Mutation::GuideSet { .. }
                | Mutation::SceneBackground { .. } => self.scene = true,
            }
        }
    }

    fn stands(&mut self, fragment: &Fragment) {
        self.nodes.insert(fragment.id.clone());
        self.parents.insert(Some(fragment.id.clone()));
        fragment
            .children
            .iter()
            .for_each(|child| self.stands(child));
    }

    fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.parents.is_empty() && !self.scene
    }
}

impl Changes {
    /// Hears what is edited in `editor`, which has a scene of `document` whole.
    pub fn of(
        document: &Document,
        scene: &str,
        links: document::Links,
        lost: impl IntoIterator<Item = String>,
        editor: &mut Editor,
    ) -> Changes {
        let guides = scene_guides(document, scene);
        let guides = guides.into_iter().enumerate();
        let guides = guides.map(|(index, guide)| Mutation::GuideInsert { index, guide });
        let _ = editor.dispatch(guides.collect(), Origin::Remote, Recording::Silent);
        let touched = Rc::new(RefCell::new(Touched::default()));
        let heard = Rc::clone(&touched);
        editor.set_applied_tap(Some(Box::new(move |batch, inverse, origin| {
            if origin != Origin::Remote {
                let mut heard = heard.borrow_mut();
                heard.hears(batch);
                heard.hears(inverse);
            }
        })));
        Changes {
            draft: document.clone(),
            scene: scene.to_owned(),
            touched,
            names: Names::default(),
            gone: HashMap::new(),
            unseen: (lost.into_iter())
                .flat_map(|name| with_all_under(&links, name))
                .collect(),
            links,
        }
    }

    pub fn draft(&self) -> &Document {
        &self.draft
    }

    pub fn is_empty(&self) -> bool {
        self.touched.borrow().is_empty()
    }

    pub fn has_unseen(&self) -> bool {
        !self.unseen.is_empty()
    }

    /// Takes what tells the names given here from every other editor's.
    pub fn stem(&mut self, stem: String) {
        self.names.stem = Some(stem);
    }

    /// The document's name for one of the editor's nodes.
    pub fn name(&self, id: &Id) -> String {
        self.names.known(id)
    }

    /// What a press goes through to what is under it.
    pub fn locked(&self) -> HashSet<Id> {
        let nodes = self.draft.nodes.iter();
        nodes
            .filter(|(_, node)| node.locked())
            .map(|(name, _)| self.names.id(name))
            .collect()
    }

    /// What was edited since the last time, and the document it was edited on.
    pub fn take(&mut self, editor: &Editor) -> Option<(DocumentDiff, Drawn)> {
        let stem = self.names.stem.clone()?;
        let touched = self.touched.take();
        if touched.is_empty() {
            return None;
        }
        let copy = editor.document();
        let mut after = self.draft.clone();
        let mut links = BTreeMap::new();
        for id in &touched.nodes {
            match copy.capture(id) {
                Some(now) => {
                    let name = self.names.of(id, &stem);
                    let kept = after.nodes.get(&name).or_else(|| self.gone.get(&name));
                    let label = now.name.as_deref().unwrap_or_default();
                    if let Some(node) = write::over(kept, &name, label, &now.node) {
                        after.nodes.insert(name, node);
                    }
                }
                None => {
                    let name = self.names.known(id);
                    let children = self.links.get(&name).into_iter().flatten();
                    let unseen = children.filter(|child| self.unseen.contains(*child));
                    let unseen =
                        unseen.flat_map(|child| with_all_under(&self.links, child.clone()));
                    let with_it: Vec<String> = unseen.chain([name]).collect();
                    for name in with_it {
                        if let Some(node) = after.nodes.remove(&name) {
                            links.insert(name.clone(), None);
                            self.gone.insert(name, node);
                        }
                    }
                }
            }
        }
        for parent in &touched.parents {
            let name = match parent {
                None => self.scene.clone(),
                Some(id) if copy.contains(id) => self.names.of(id, &stem),
                Some(_) => continue,
            };
            let children = copy.children(parent.as_ref());
            let shown = children.iter().map(|id| self.names.of(id, &stem));
            let shown: Vec<String> = shown.collect();
            let stands: HashSet<String> = shown.iter().cloned().collect();
            let was = self.links.get(&name).map_or(&[][..], Vec::as_slice);
            let whole = with_all_there_were(was, shown);
            let children: Vec<String> = (whole.iter())
                .filter(|child| stands.contains(*child) || self.unseen.contains(*child))
                .cloned()
                .collect();
            let unseen = children.iter().filter(|child| self.unseen.contains(*child));
            // It comes back with what it stood under.
            for name in unseen.flat_map(|child| with_all_under(&self.links, child.clone())) {
                if let Some(node) = self.gone.remove(&name) {
                    links.insert(name.clone(), self.links.get(&name).cloned());
                    after.nodes.insert(name, node);
                }
            }
            // One that never had a child has no list of them.
            if children.is_empty() && !self.links.contains_key(&name) {
                continue;
            }
            self.links.insert(name.clone(), whole);
            links.insert(name, Some(children));
        }
        if !links.is_empty() {
            after.relink(links);
        }
        if touched.scene {
            self.say_the_scene(&mut after, editor);
        }
        let diff = self.draft.diff_to(&after);
        if diff.is_empty() {
            return None;
        }
        let drawn = self.draft.drawn();
        self.draft = after;
        Some((diff, drawn))
    }

    fn say_the_scene(&self, after: &mut Document, editor: &Editor) {
        let Some(scene) = after.nodes.get(&self.scene) else {
            return;
        };
        let mut fields = scene.fields();
        if let Some(color) = editor.background_color() {
            fields.insert("background_color".to_owned(), write::color(color));
        }
        let guides = editor.guides().iter().map(|guide| {
            let axis = match guide.axis {
                Axis::X => "x",
                Axis::Y => "y",
            };
            json!({"axis": axis, "offset": write::number(guide.offset)})
        });
        fields.insert("guides".to_owned(), Value::Array(guides.collect()));
        if let Ok(scene) = document::Node::of(&Value::Object(fields)) {
            after.nodes.insert(self.scene.clone(), scene);
        }
    }

    /// Brings `editor` to `shown`, the document as others and this editor left it, with all that was
    /// edited here told already. Undo keeps to what was done here.
    pub fn take_in(&mut self, shown: &Document, editor: &mut Editor) {
        let diff = self.draft.diff_to(shown);
        if diff.is_empty() {
            return;
        }
        let was = self.draft.links();
        let is = shown.links();
        let known: HashSet<String> = diff.nodes.keys().cloned().collect();
        let selected = editor.selection().to_vec();
        let before = std::mem::replace(&mut self.draft, shown.clone());
        self.links.extend(is.clone());
        // What others changed or put elsewhere is taken out first, wherever it stands, and all that
        // is not there then is put in, so no node is asked to stand in two places on the way.
        let (parents_were, parents_are) = (parents(&was), parents(&is));
        let elsewhere = (parents_were.iter())
            .filter(|(name, parent)| parents_are.get(*name) != Some(*parent))
            .map(|(name, _)| *name);
        for name in elsewhere.chain(&known) {
            let id = self.names.id(name);
            if editor.document().contains(&id) {
                applies(editor, Mutation::Remove { id });
            }
        }
        let mut order = vec![(self.scene.clone(), None::<Id>)];
        let mut placed = HashSet::from([self.scene.clone()]);
        while let Some((parent, parent_id)) = order.pop() {
            let mut index = 0;
            for child in is.get(&parent).into_iter().flatten() {
                if !placed.insert(child.clone()) {
                    continue;
                }
                let id = self.names.id(child);
                let is_there = match editor.document().contains(&id) {
                    true => {
                        let siblings = editor.document().children(parent_id.as_ref());
                        let to = Mutation::Move {
                            ids: vec![id.clone()],
                            parent: parent_id.clone(),
                            index,
                        };
                        order.push((child.clone(), Some(id.clone())));
                        siblings.get(index) == Some(&id) || applies(editor, to)
                    }
                    false => {
                        let fragment = self.fragment(child, &is, &mut placed);
                        fragment.is_some_and(|fragment| {
                            let insert = Mutation::Insert {
                                parent: parent_id.clone(),
                                index,
                                fragment: Box::new(fragment),
                            };
                            applies(editor, insert)
                        })
                    }
                };
                match is_there {
                    true => index += 1,
                    false => self.unseen.extend(with_all_under(&is, child.clone())),
                }
            }
        }
        if known.contains(&self.scene) {
            self.take_in_the_scene(&before, editor);
        }
        let selected = selected.into_iter();
        let selected = selected
            .filter(|id| editor.document().contains(id))
            .collect();
        editor.set_selection(selected);
    }

    fn take_in_the_scene(&self, before: &Document, editor: &mut Editor) {
        let mut batch = Vec::new();
        let guides = scene_guides(&self.draft, &self.scene);
        if scene_guides(before, &self.scene) != guides {
            let old = (0..editor.guides().len()).rev();
            batch.extend(old.map(|index| Mutation::GuideRemove { index }));
            let new = guides.into_iter().enumerate();
            batch.extend(new.map(|(index, guide)| Mutation::GuideInsert { index, guide }));
        }
        let color = read::background(&self.draft, &self.scene);
        if color != editor.background_color() {
            batch.push(Mutation::SceneBackground { color });
        }
        let _ = editor.dispatch(batch, Origin::Remote, Recording::Silent);
    }

    /// A node and all under it that is not `placed` yet.
    fn fragment(
        &mut self,
        name: &str,
        links: &document::Links,
        placed: &mut HashSet<String>,
    ) -> Option<Fragment> {
        let kept = self.draft.nodes.get(name)?.clone();
        let mut children = Vec::new();
        for child in links.get(name).into_iter().flatten() {
            if placed.insert(child.clone()) {
                children.extend(self.fragment(child, links, placed));
            }
        }
        let label = kept.fields().remove("name");
        let Some(node) = read::record(&kept) else {
            self.unseen.extend(with_all_under(links, name.to_owned()));
            return None;
        };
        self.unseen.remove(name);
        Some(Fragment {
            id: self.names.id(name),
            name: label.and_then(|label| label.as_str().map(str::to_owned)),
            node,
            children,
        })
    }

    /// Nodes of the document as the clipboard has them, each with all under it.
    pub fn copied(&self, ids: &[Id], copy: &WorkingCopy) -> Value {
        let links = self.draft.links();
        let roots: Vec<Value> = (ids.iter())
            .filter_map(|id| {
                let node = self.whole(&self.names.known(id), &links, &mut HashSet::new())?;
                let at = copy.node_world_transform(id);
                Some(json!({"node": node, "at": [at.x(), at.y()]}))
            })
            .collect();
        json!({"grida": roots})
    }

    fn whole(
        &self,
        name: &str,
        links: &document::Links,
        above: &mut HashSet<String>,
    ) -> Option<Value> {
        let mut fields = self.draft.nodes.get(name)?.fields();
        if !above.insert(name.to_owned()) {
            return None;
        }
        let children = links.get(name).into_iter().flatten();
        let children: Vec<Value> = children
            .filter_map(|child| self.whole(child, links, above))
            .collect();
        above.remove(name);
        fields.insert("children".to_owned(), Value::Array(children));
        Some(Value::Object(fields))
    }

    /// A node the clipboard has, under new names, with what Grida's model has no place for kept for
    /// when it is written.
    pub fn pasted(&mut self, node: &Value) -> Option<Fragment> {
        let stem = self.names.stem.clone()?;
        let mut fields: Map<String, Value> = node.as_object()?.clone();
        let children = fields.remove("children");
        let children = children.as_ref().and_then(Value::as_array);
        let children = (children.into_iter().flatten())
            .filter_map(|child| self.pasted(child))
            .collect();
        let id = format!("{PASTED}{}", self.names.by_id.len() + 1);
        let name = self.names.made(&id, &stem);
        fields.insert("id".to_owned(), json!(name));
        let label = fields.get("name").and_then(Value::as_str);
        let label = label.map(str::to_owned);
        let kept = document::Node::of(&Value::Object(fields)).ok()?;
        let record = read::record(&kept)?;
        self.gone.insert(name, kept);
        Some(Fragment {
            id,
            name: label,
            node: record,
            children,
        })
    }
}

/// `name` and all that stands under it.
fn with_all_under(links: &document::Links, name: String) -> Vec<String> {
    let mut all = vec![name];
    let mut at = 0;
    while let Some(name) = all.get(at) {
        let below = links.get(name).into_iter().flatten();
        let below: Vec<String> = below
            .filter(|child| !all.contains(child))
            .cloned()
            .collect();
        all.extend(below);
        at += 1;
    }
    all
}

/// `now` with all else that `was` there, each after the one it stood after: what is unseen stands
/// there still, and what was removed or moved away has its place there for an undo.
fn with_all_there_were(was: &[String], mut now: Vec<String>) -> Vec<String> {
    let stands: HashSet<String> = now.iter().cloned().collect();
    let mut before: Option<&String> = None;
    for child in was {
        if !stands.contains(child) {
            let before = before.and_then(|before| now.iter().position(|one| one == before));
            now.insert(before.map_or(0, |before| before + 1), child.clone());
        }
        before = Some(child);
    }
    now
}

fn scene_guides(document: &Document, scene: &str) -> Vec<Guide> {
    let fields = document.nodes.get(scene).map(document::Node::fields);
    let guides = fields.and_then(|mut fields| fields.remove("guides"));
    let guides = guides.as_ref().and_then(Value::as_array).cloned();
    let guide = |guide: Value| {
        let axis = match guide.get("axis")?.as_str()? {
            "x" => Axis::X,
            "y" => Axis::Y,
            _ => return None,
        };
        let offset = guide.get("offset")?.as_f64()? as f32;
        Some(Guide { axis, offset })
    };
    (guides.into_iter().flatten()).filter_map(guide).collect()
}

/// Does what others did, and says whether the editor could.
fn applies(editor: &mut Editor, mutation: Mutation) -> bool {
    let done = editor.dispatch(vec![mutation], Origin::Remote, Recording::Silent);
    done.is_ok()
}

/// What each node stands under.
fn parents(links: &document::Links) -> HashMap<&String, &String> {
    let links = links.iter();
    links
        .flat_map(|(parent, children)| children.iter().map(move |child| (child, parent)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_nodes_own_lock_keeps_a_press_from_it_by_the_id_the_editor_knows_it_by() {
        let file = br#"{"clock":0,"scenes":[],"nodes":{
            "a":{"lock\u0065d" : true},
            "b":{"locked":false,"note":{"locked":true}},
            "c":{"note":"locked"}
        }}"#;
        let mut changes = Changes {
            draft: Document::read(file, &Document::default()).unwrap(),
            scene: String::new(),
            touched: Rc::default(),
            names: Names::default(),
            gone: HashMap::new(),
            links: document::Links::default(),
            unseen: HashSet::new(),
        };
        assert_eq!(changes.locked(), HashSet::from(["a".to_owned()]));
        let made = "t1".to_owned();
        let name = changes.names.made(&made, "0a");
        let locked = document::Node::of(&json!({"locked": true})).unwrap();
        changes.draft.nodes.insert(name.clone(), locked);
        assert_eq!(
            changes.locked(),
            HashSet::from(["a".to_owned(), made.clone()])
        );
        assert_eq!(changes.name(&made), name);
    }
}
