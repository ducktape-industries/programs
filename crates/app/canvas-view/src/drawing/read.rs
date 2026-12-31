//! A frame of a document as Grida's scene, or a whole scene of it: the nodes and all under them,
//! each read by Grida's own reader. What that reader does not know yet, a text with styles of its
//! own in its parts, is read here by asking it for each style as a plain text's.
use std::collections::{HashMap, HashSet};

use grida::cg::CGColor;
use grida::cg::types::{AttributedString, StyledTextRun};
use grida::io::id_converter::IdConverter;
use grida::io::io_grida::{JSONCanvasFile, JSONDocument, JSONNode};
use grida::node::scene_graph::{Parent, SceneGraph};
use grida::node::schema::{AttributedTextNodeRec, Node, NodeId, Scene, TextSpanNodeRec};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::document::{Document, Links};

const SCENE: &str = "scene";

/// The form of Grida's own files that this network's nodes are written in.
const FORM: &str = "0.91.0-beta+20260311";

/// Nodes as Grida holds them, and the name the document has for each.
pub struct Read {
    pub scene: Scene,
    pub ids: HashMap<NodeId, String>,
}

/// A node Grida's reader does not know, and why.
pub struct Lost {
    pub name: String,
    pub why: serde_json::Error,
}

/// A text whose parts have styles of their own.
#[derive(Deserialize)]
struct Lettered {
    styled_runs: Option<Vec<Run>>,
}

/// One part of it, counted in UTF-16 units as Grida's editor counts.
#[derive(Deserialize)]
struct Run {
    start: usize,
    end: usize,
    style: Map<String, Value>,
    #[serde(default)]
    fill_paints: Option<Value>,
}

/// One frame alone, with what of it is not read added to `lost`.
pub fn frame(
    document: &Document,
    links: &Links,
    frame: &str,
    lost: &mut Vec<Lost>,
) -> Option<Read> {
    let read = nodes(document, links, vec![frame.to_owned()], None, lost)?;
    read.ids.values().any(|id| id == frame).then_some(read)
}

/// All that stands in one of the document's scenes, for more to be made in it: a graph Grida reads
/// whole counts none of its nodes, and would give the next one the number of its first.
pub fn scene(
    document: &Document,
    links: &Links,
    scene: &str,
    lost: &mut Vec<Lost>,
) -> Option<Read> {
    let roots = links.get(scene).cloned().unwrap_or_default();
    let read = nodes(document, links, roots, Some(scene), lost)?;
    let mut counted = Read {
        scene: Scene {
            name: read.scene.name.clone(),
            graph: SceneGraph::new(),
            background_color: read.scene.background_color,
        },
        ids: HashMap::new(),
    };
    for root in read.scene.graph.roots() {
        counted.takes(&read, *root, Parent::Root);
    }
    Some(counted)
}

impl Read {
    /// Makes a node of `from` here, and all under it.
    fn takes(&mut self, from: &Read, id: NodeId, parent: Parent) {
        let graph = &from.scene.graph;
        let Ok(node) = graph.get_node(&id) else {
            return;
        };
        let made = self.scene.graph.append_child(node.clone(), parent);
        if let Some(name) = graph.get_name(&id) {
            self.scene.graph.set_name(made, name.to_owned());
        }
        if let Some(name) = from.ids.get(&id) {
            self.ids.insert(made, name.clone());
        }
        for child in graph.get_children(&id).into_iter().flatten() {
            self.takes(from, *child, Parent::NodeId(made));
        }
    }
}

/// `roots` and all under them, each once however often it is linked; the scene's own look is
/// `scene`'s.
fn nodes(
    document: &Document,
    links: &Links,
    roots: Vec<String>,
    scene: Option<&str>,
    lost: &mut Vec<Lost>,
) -> Option<Read> {
    let mut nodes = HashMap::new();
    let mut children: HashMap<String, Option<Vec<String>>> = HashMap::new();
    let mut lettered = Vec::new();
    let mut linked = HashSet::new();
    let roots: Vec<String> = (roots.into_iter())
        .filter(|id| linked.insert(id.clone()))
        .collect();
    let mut unread = roots.clone();
    while let Some(id) = unread.pop() {
        let Some(text) = document.nodes.get(&id).map(|node| node.text()) else {
            continue;
        };
        let (node, runs) = match node(text) {
            Ok(read) => read,
            Err(why) => {
                lost.push(Lost { name: id, why });
                continue;
            }
        };
        if let Some(runs) = runs {
            lettered.push((id.clone(), runs));
        }
        nodes.insert(id.clone(), node);
        let below = links.get(&id).into_iter().flatten();
        let below: Vec<String> = (below.filter(|child| linked.insert((*child).clone())))
            .cloned()
            .collect();
        unread.extend(below.iter().cloned());
        children.insert(id, Some(below));
    }
    let roots = roots.into_iter().filter(|id| nodes.contains_key(id));
    children.insert(SCENE.to_owned(), Some(roots.collect()));
    let own = scene.and_then(|scene| document.nodes.get(scene));
    if let Some(Ok(scene)) = own.map(|scene| serde_json::from_str(scene.text())) {
        nodes.insert(SCENE.to_owned(), scene);
    }
    let mut ids = IdConverter::new();
    let file = JSONCanvasFile {
        version: FORM.to_owned(),
        document: JSONDocument {
            bitmaps: HashMap::new(),
            properties: HashMap::new(),
            nodes,
            scenes_ref: vec![SCENE.to_owned()],
            links: children,
            entry_scene_id: Some(SCENE.to_owned()),
        },
    };
    let mut scene = ids.convert_json_canvas_file(file).ok()?;
    for (id, runs) in lettered {
        let Some(id) = ids.get_internal_id(&id) else {
            continue;
        };
        let Ok(Node::TextSpan(plain)) = scene.graph.get_node(&id) else {
            continue;
        };
        let node = Node::AttributedText(attributed(plain.clone(), runs));
        let _ = scene.graph.replace_node(id, node);
    }
    let ids = ids.internal_to_string;
    Some(Read { scene, ids })
}

/// One node by itself, as an editor has it.
pub fn record(node: &crate::document::Node) -> Option<Node> {
    let (read, runs) = self::node(node.text()).ok()?;
    match (Node::from(read), runs) {
        (Node::TextSpan(plain), Some(runs)) => Some(Node::AttributedText(attributed(plain, runs))),
        (read, _) => Some(read),
    }
}

fn node(text: &str) -> Result<(JSONNode, Option<Vec<StyledTextRun>>), serde_json::Error> {
    let parts: Lettered = serde_json::from_str(text)?;
    let Some(mut runs) = parts.styled_runs else {
        return Ok((serde_json::from_str(text)?, None));
    };
    let mut fields: Map<String, Value> = serde_json::from_str(text)?;
    fields.remove("styled_runs");
    if let Some(style) = fields.remove("default_style") {
        let style: Map<String, Value> = serde_json::from_value(style)?;
        fields.extend(style);
    }
    let words = fields.get("text").and_then(Value::as_str);
    let words = words.unwrap_or_default().to_owned();
    // A text whose one part is all of it is a plain one, whose words an editor can change.
    let is_whole = |run: &Run| run.start == 0 && byte_at(&words, run.end) == words.len();
    if runs.len() < 2 && runs.iter().all(is_whole) {
        if let Some(run) = runs.pop() {
            fields.extend(run.style);
            if let Some(paints) = run.fill_paints {
                fields.remove("fill");
                fields.insert("fill_paints".to_owned(), paints);
            }
        }
        return Ok((serde_json::from_value(Value::Object(fields))?, None));
    }
    let runs = (runs.into_iter())
        .filter_map(|run| {
            let mut styled = fields.clone();
            styled.extend(run.style);
            let painted = run.fill_paints.is_some();
            if let Some(paints) = run.fill_paints {
                styled.remove("fill");
                styled.insert("fill_paints".to_owned(), paints);
            }
            let read: JSONNode = serde_json::from_value(Value::Object(styled)).ok()?;
            let JSONNode::TextSpan(read) = read else {
                return None;
            };
            let read = TextSpanNodeRec::from(read);
            Some(StyledTextRun {
                start: byte_at(&words, run.start) as u32,
                end: byte_at(&words, run.end) as u32,
                style: read.text_style,
                fills: painted.then(|| read.fills.iter().cloned().collect()),
                strokes: None,
                stroke_width: None,
                stroke_align: None,
            })
        })
        .collect();
    let node = serde_json::from_value(Value::Object(fields))?;
    Ok((node, Some(runs)))
}

fn byte_at(words: &str, unit: usize) -> usize {
    let mut units = 0;
    for (at, letter) in words.char_indices() {
        if units >= unit {
            return at;
        }
        units += letter.len_utf16();
    }
    words.len()
}

fn attributed(plain: TextSpanNodeRec, runs: Vec<StyledTextRun>) -> AttributedTextNodeRec {
    AttributedTextNodeRec {
        active: plain.active,
        transform: plain.transform,
        width: plain.width,
        layout_child: plain.layout_child,
        height: plain.height,
        attributed_string: AttributedString {
            text: plain.text,
            runs,
        },
        default_style: plain.text_style,
        text_align: plain.text_align,
        text_align_vertical: plain.text_align_vertical,
        max_lines: plain.max_lines,
        ellipsis: plain.ellipsis,
        fills: plain.fills,
        strokes: plain.strokes,
        stroke_width: plain.stroke_width,
        stroke_align: plain.stroke_align,
        opacity: plain.opacity,
        blend_mode: plain.blend_mode,
        mask: plain.mask,
        effects: plain.effects,
    }
}

/// The colour round the frames of a scene.
pub fn background(document: &Document, scene: &str) -> Option<CGColor> {
    let fields = document.nodes.get(scene)?.fields();
    let color = fields.get("background_color")?;
    let part = |key: &str| {
        let part = color.get(key).and_then(Value::as_f64).unwrap_or_default();
        (part * 255.).round() as u8
    };
    Some(CGColor::from_rgba(
        part("r"),
        part("g"),
        part("b"),
        part("a"),
    ))
}
