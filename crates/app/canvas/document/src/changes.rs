//! What is edited here, told from the document it is edited in: which nodes Grida's editor touched,
//! what each says now beside what the document says of it, and what others saved meanwhile put into
//! the editor in turn.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use grida::cg::types::ResourceRef;
use grida_editor::document::{Fragment, Id, Mutation, WorkingCopy};
use grida_editor::editor::{Editor, Recording};
use grida_editor::history::Origin;

use crate::document::{Did, Document, Edit, Node, Pictures, come, keep_picture};
use crate::file;
use crate::read::{self, Read};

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
    /// What was locked when it was removed here, or put down so: the editor knows no locks, and an
    /// undo brings back what was removed.
    locked: HashSet<String>,
    /// Every picture the document had, for an undo to show again, and those kept here for what is not
    /// told yet.
    pictures: Pictures,
    /// The frames the editor has without what stands in them.
    shut: BTreeSet<String>,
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
    fn of(&mut self, id: &Id, stem: &str, document: &Document) -> String {
        match is_made_here(id) {
            true => self.made(id, stem, document),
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

    fn made(&mut self, id: &Id, stem: &str, document: &Document) -> String {
        let count = self.by_id.len() + 1;
        let name = (self.by_id.entry(id.clone()))
            .or_insert_with(|| document.free_id(format!("{stem}-{count}")));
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
    /// One scene of `document` in an editor, and what is edited there heard.
    pub fn open(document: &Document, scene: &str) -> Option<(Editor, Changes)> {
        Changes::over(document, scene, read::scene(document, scene)?)
    }

    /// The same, with nothing in any of its frames until `opens` is asked for that one: whoever draws
    /// on a screen or two of a canvas of hundreds pays for no other.
    pub fn open_shut(document: &Document, scene: &str) -> Option<(Editor, Changes)> {
        let (editor, mut changes) = Changes::over(document, scene, read::frames(document, scene)?)?;
        changes.shut = document.children(scene).iter().cloned().collect();
        Some((editor, changes))
    }

    /// Has the editor have what stands in `frame` as well, and says whether it can. Each node goes in by
    /// itself, and what the editor would have painted anew is let go of at once: for every node that is
    /// touched it looks through all that were touched before.
    pub fn opens(&mut self, frame: &str, editor: &mut Editor) -> bool {
        if !self.shut.remove(frame) {
            return true;
        }
        let mut holds = vec![frame];
        while let Some(parent) = holds.pop() {
            let children = self.draft.children(parent);
            let alone = children.iter().filter_map(|child| self.alone(child));
            for (index, fragment) in alone.enumerate() {
                let insert = Mutation::Insert {
                    parent: Some(self.names.id(parent)),
                    index,
                    fragment: Box::new(fragment),
                };
                if !applies(editor, insert) {
                    return false;
                }
                editor.take_damage();
            }
            holds.extend(children.iter().map(String::as_str));
        }
        true
    }

    fn over(document: &Document, scene: &str, read: Read) -> Option<(Editor, Changes)> {
        let Read { scene: read, ids } = read;
        let ids = ids.into_iter().map(|(node, name)| (node, given(&name)));
        let mut editor = Editor::new(WorkingCopy::from_scene(read, ids.collect()));
        let guides = &document.scenes.get(scene)?.guides;
        let guides = guides.iter().copied().enumerate();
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
        let changes = Changes {
            draft: document.clone(),
            scene: scene.to_owned(),
            touched,
            names: Names::default(),
            locked: HashSet::new(),
            pictures: document.pictures.clone(),
            shut: BTreeSet::new(),
        };
        Some((editor, changes))
    }

    pub fn draft(&self) -> &Document {
        &self.draft
    }

    pub fn is_empty(&self) -> bool {
        self.touched.borrow().is_empty()
    }

    /// Takes what tells the names given here from every other editor's.
    pub fn stem(&mut self, stem: String) {
        self.names.stem = Some(stem);
    }

    /// The editor's id for one of the document's nodes.
    pub fn id(&self, name: &str) -> Id {
        self.names.id(name)
    }

    /// The document's name for one of the editor's nodes.
    pub fn name(&self, id: &Id) -> String {
        self.names.known(id)
    }

    /// What a press goes through to what is under it.
    pub fn locked(&self) -> HashSet<Id> {
        let nodes = self.draft.nodes.iter();
        nodes
            .filter(|(_, node)| node.is_locked)
            .map(|(name, _)| self.names.id(name))
            .collect()
    }

    /// Keeps a picture for what is painted with it here, and answers what a paint calls it. The draft
    /// has it once what shows it is told, which is how whoever hears of that gets it.
    pub fn keeps_picture(&mut self, ext: &str, bytes: &[u8]) -> ResourceRef {
        keep_picture(&mut self.pictures, ext, bytes)
    }

    /// Every picture that can be painted with here.
    pub fn pictures(&self) -> &Pictures {
        &self.pictures
    }

    /// What was edited since the last time.
    pub fn take(&mut self, editor: &Editor) -> Option<Edit> {
        let was = Arc::clone(&self.draft.tree);
        let did = self.takes(editor)?;
        Some(Edit::of(did, [was, Arc::clone(&self.draft.tree)]))
    }

    /// The same without the whole trees, so that many steps taken one by one cost what they touch and
    /// not the canvas each time.
    pub fn takes(&mut self, editor: &Editor) -> Option<Did> {
        let stem = self.names.stem.clone()?;
        let touched = self.touched.take();
        if touched.is_empty() {
            return None;
        }
        let copy = editor.document();
        let mut links = BTreeMap::new();
        let mut gone = Vec::new();
        let mut set = BTreeMap::new();
        for id in &touched.nodes {
            let Some(now) = copy.capture(id) else {
                let name = self.names.known(id);
                let was = self.draft.nodes.get(&name);
                if was.is_some_and(|node| node.is_locked) {
                    self.locked.insert(name.clone());
                }
                links.insert(name.clone(), None);
                gone.push((name, None));
                continue;
            };
            let name = self.names.of(id, &stem, &self.draft);
            let is_locked = match self.draft.nodes.get(&name) {
                Some(node) => node.is_locked,
                None => self.locked.contains(&name),
            };
            if file::keeps(&now.node) {
                set.insert(name, Node::of(now.node, now.name, is_locked));
            }
        }
        let set = file::settled(set).into_iter();
        let nodes: BTreeMap<String, Option<Node>> = set
            .map(|(name, node)| (name, Some(node)))
            .chain(gone)
            .collect();
        for parent in &touched.parents {
            let name = match parent {
                None => self.scene.clone(),
                Some(id) if copy.contains(id) => self.names.of(id, &stem, &self.draft),
                Some(_) => continue,
            };
            let children = copy.children(parent.as_ref());
            let children = children
                .iter()
                .map(|id| self.names.of(id, &stem, &self.draft));
            let children = children.filter(|child| match nodes.get(child) {
                Some(node) => node.is_some(),
                None => self.draft.nodes.contains_key(child),
            });
            let children: Vec<String> = children.collect();
            links.insert(name, Some(children).filter(|children| !children.is_empty()));
        }
        let did = self.did(nodes, links, touched.scene.then_some(editor));
        self.draft.does(&did);
        (!did.is_empty()).then_some(did)
    }

    /// What is another in `nodes`, in the children `links` gives and in the scene `editor` has than in
    /// the draft.
    fn did(
        &self,
        nodes: BTreeMap<String, Option<Node>>,
        links: BTreeMap<String, Option<Vec<String>>>,
        editor: Option<&Editor>,
    ) -> Did {
        let draft = &self.draft;
        let nodes = nodes.into_iter().map(|(name, is)| {
            let was = draft.nodes.get(&name).cloned();
            (name, [was, is])
        });
        let links = links.into_iter().map(|(parent, is)| {
            let was = draft.tree.get(&parent).cloned();
            (parent, [was, is])
        });
        let links: BTreeMap<_, _> = links.filter(|(_, [was, is])| was != is).collect();
        let mut nodes: BTreeMap<_, _> = nodes.filter(|(_, [was, is])| was != is).collect();
        for [was, is] in links.values() {
            let [was, is] = [was, is].map(|ids| ids.as_deref().unwrap_or_default());
            for id in come(was, is).filter(|id| draft.nodes.contains_key(*id)) {
                let stands = || {
                    let node = draft.nodes.get(id);
                    [node.cloned(), node.cloned()]
                };
                nodes.entry(id.clone()).or_insert_with(stands);
            }
        }
        let scene = draft.scenes.get(&self.scene);
        let scene = scene.zip(editor).map(|(was, editor)| {
            let mut is = was.clone();
            is.ground = editor.background_color();
            is.guides = editor.guides().to_vec();
            (self.scene.clone(), [Some(was.clone()), Some(is)])
        });
        // Those the draft has already are not the edit's to bring: somebody may have put another under
        // the name since. One an undo brings back may have been let go of meanwhile.
        let shown = nodes.values().filter_map(|[_, is]| is.as_ref());
        let shown = shown.flat_map(|node| file::named(node.record()));
        let new = shown.filter(|name| !draft.pictures.contains_key(*name));
        let pictures = new.filter_map(|name| self.pictures.get_key_value(name));
        let pictures = pictures
            .map(|(name, picture)| (name.clone(), picture.clone()))
            .collect();
        Did {
            nodes,
            scenes: scene
                .filter(|(_, [was, is])| was != is)
                .into_iter()
                .collect(),
            links,
            pictures,
        }
    }

    /// Brings `editor` to `shown`, the document as others and this editor left it, with all that was
    /// edited here told already. Undo keeps to what was done here.
    pub fn take_in(&mut self, shown: &Document, editor: &mut Editor) {
        let edit = self.draft.edit_to(shown);
        // An import can replace a picture without changing a single layer in the editor.
        self.pictures.extend(shown.pictures.clone());
        let before = std::mem::replace(&mut self.draft, shown.clone());
        if edit.is_empty() {
            return;
        }
        // What a frame holds is put in below, as anything the editor doesn't have.
        self.shut.clear();
        let selected = editor.selection().to_vec();
        // What others changed or put elsewhere is taken out first, wherever it stands, and all that
        // is not there then is put in, so no node is asked to stand in two places on the way.
        for name in edit.nodes.keys() {
            let id = self.names.id(name);
            if editor.document().contains(&id) {
                applies(editor, Mutation::Remove { id });
            }
        }
        let mut order = vec![(self.scene.clone(), None::<Id>)];
        while let Some((parent, parent_id)) = order.pop() {
            let mut index = 0;
            for child in shown.children(&parent) {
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
                    false => self.fragment(child).is_some_and(|fragment| {
                        let insert = Mutation::Insert {
                            parent: parent_id.clone(),
                            index,
                            fragment: Box::new(fragment),
                        };
                        applies(editor, insert)
                    }),
                };
                index += usize::from(is_there);
            }
        }
        self.take_in_the_scene(&before, editor);
        let selected = selected.into_iter();
        let selected = selected
            .filter(|id| editor.document().contains(id))
            .collect();
        editor.set_selection(selected);
    }

    fn take_in_the_scene(&self, before: &Document, editor: &mut Editor) {
        let was = before.scenes.get(&self.scene);
        let Some(is) = self.draft.scenes.get(&self.scene) else {
            return;
        };
        let mut batch = Vec::new();
        if was.map(|was| &was.guides) != Some(&is.guides) {
            let old = (0..editor.guides().len()).rev();
            batch.extend(old.map(|index| Mutation::GuideRemove { index }));
            let new = is.guides.iter().copied().enumerate();
            batch.extend(new.map(|(index, guide)| Mutation::GuideInsert { index, guide }));
        }
        let color = is.ground;
        if color != editor.background_color() {
            batch.push(Mutation::SceneBackground { color });
        }
        if !batch.is_empty() {
            let _ = editor.dispatch(batch, Origin::Remote, Recording::Silent);
        }
    }

    /// A node of the document without what stands in it.
    fn alone(&self, name: &str) -> Option<Fragment> {
        let node = self.draft.nodes.get(name)?;
        Some(Fragment {
            id: self.names.id(name),
            name: node.name.clone(),
            node: node.record().clone(),
            children: Vec::new(),
        })
    }

    /// A node of the document and all under it.
    fn fragment(&self, name: &str) -> Option<Fragment> {
        let children = self.draft.children(name).iter();
        Some(Fragment {
            children: children.filter_map(|child| self.fragment(child)).collect(),
            ..self.alone(name)?
        })
    }

    /// Nodes of the document as the clipboard has them, each with all under it and where it stands
    /// on the canvas.
    pub fn copied(&self, ids: &[Id], copy: &WorkingCopy) -> Document {
        let names: Vec<String> = ids.iter().map(|id| self.names.known(id)).collect();
        let roots = names.iter().zip(ids).map(|(name, id)| {
            let at = copy.node_world_transform(id);
            (name.as_str(), [at.x(), at.y()])
        });
        self.draft.taken_out(&roots.collect::<Vec<_>>())
    }

    /// The node `name` of what the clipboard has and all under it, under new names.
    pub fn pasted(&mut self, copied: &Document, name: &str) -> Option<Fragment> {
        // Never replace another layer's picture to paste one under the same name.
        if copied
            .pictures
            .iter()
            .any(|(key, picture)| self.pictures.get(key).is_some_and(|kept| kept != picture))
        {
            return None;
        }
        self.pictures.extend(copied.pictures.clone());
        self.paste_layer(copied, name)
    }

    fn paste_layer(&mut self, copied: &Document, name: &str) -> Option<Fragment> {
        let stem = self.names.stem.clone()?;
        let node = copied.nodes.get(name)?;
        let children = copied.children(name).iter();
        let children = children
            .filter_map(|child| self.paste_layer(copied, child))
            .collect();
        let id = format!("{PASTED}{}", self.names.by_id.len() + 1);
        let made = self.names.made(&id, &stem, &self.draft);
        if node.is_locked {
            self.locked.insert(made);
        }
        Some(Fragment {
            id,
            name: node.name.clone(),
            node: node.record().clone(),
            children,
        })
    }
}

/// Does what others did, and says whether the editor could.
fn applies(editor: &mut Editor, mutation: Mutation) -> bool {
    let done = editor.dispatch(vec![mutation], Origin::Remote, Recording::Silent);
    done.is_ok()
}

#[cfg(test)]
mod tests;
