//! What a key, a menu or a button of the canvas's does, by Grida's own names for it.
use std::cmp::Reverse;
use std::collections::HashSet;

use canvas_document::Area;
use grida_editor::align;
use grida_editor::arrange::{self, ZOrder};
use grida_editor::command::Command;
use grida_editor::document::NodeKind;
use grida_editor::grouping::{self, WrapKind};
use grida_editor::mode;
use grida_editor::traverse;

use super::*;

/// Room left round what the camera is sent to.
const MARGIN: f32 = 64.;

impl Editing {
    /// Does it, and says whether there was anything to do.
    pub fn command(&mut self, stage: &mut Stage, command: Command, now: u64) -> bool {
        let is_done = self.did(stage, command, now);
        self.settle();
        is_done
    }

    fn did(&mut self, stage: &mut Stage, command: Command, now: u64) -> bool {
        let has_any = !self.editor.selection().is_empty();
        match command {
            Command::Undo => self.editor.undo(),
            Command::Redo => self.editor.redo(),
            Command::Copy | Command::CopyAsPng if has_any => self.copy(),
            Command::Cut if has_any => self.copy() && self.delete(),
            Command::Paste => {
                self.asks.push(Asks::Paste);
                true
            }
            Command::Duplicate if has_any => {
                let offset = (self.interpreter).duplicate_offset(&self.editor, &self.scene());
                self.interpreter.duplicate(&mut self.editor, offset);
                true
            }
            // What is edited here is saved as it is done.
            Command::Save => true,
            Command::CopyName => {
                let name = match self.editor.selection() {
                    [id] => self.editor.document().node_name(id),
                    _ => None,
                };
                self.asks.extend(name.clone().map(Asks::Copy));
                name.is_some()
            }
            Command::CopyId => {
                let id = match self.editor.selection() {
                    [id] => Some(self.changes.name(id)),
                    _ => None,
                };
                self.asks.extend(id.clone().map(Asks::Copy));
                id.is_some()
            }
            Command::DeleteSubSelection => match &mut self.mode {
                EditMode::Vector(mode) => mode.delete(&mut self.editor),
                _ => false,
            },
            Command::DeleteSelection if has_any => self.delete(),
            Command::SelectAll => {
                let all = traverse::select_all(self.editor.document(), self.editor.selection());
                self.chooses(all)
            }
            Command::EscapeLadder => self.steps_back(stage),
            Command::EnterContentEdit => self.enters(),
            Command::SelectChildren if has_any => {
                let document = self.editor.document();
                let children = traverse::children_union(document, self.editor.selection());
                self.shows(stage, children);
                true
            }
            Command::SelectParent if has_any => {
                let document = self.editor.document();
                let parents = traverse::parents_union(document, self.editor.selection());
                self.shows(stage, parents.unwrap_or_default());
                true
            }
            Command::NextSibling | Command::PrevSibling => {
                let is_next = command == Command::NextSibling;
                let document = self.editor.document();
                let next = traverse::sibling(document, self.editor.selection(), is_next);
                self.shows(stage, next.into_iter().collect())
            }
            Command::NudgeSelection { dx, dy } if has_any => {
                let chosen = self.editor.selection().to_vec();
                (self.interpreter).nudge(&mut self.editor, &chosen, dx, dy);
                true
            }
            Command::PanCamera { dx, dy } => {
                stage.pan([-dx, -dy]);
                true
            }
            Command::ResizeNudge { dw, dh } => {
                let chosen = self.editor.selection().to_vec();
                (self.interpreter).resize_nudge(&mut self.editor, &chosen, dw, dh)
            }
            Command::SetTool(tool) => {
                self.takes_tool(tool);
                true
            }
            Command::PenTool => self.takes_pen(),
            Command::HandTool => {
                self.takes_tool(Tool::Cursor);
                self.is_hand = true;
                true
            }
            Command::HandHold | Command::ZoomHold => true,
            Command::BringToFront => self.reorders(ZOrder::Front),
            Command::SendToBack => self.reorders(ZOrder::Back),
            Command::BringForward => self.reorders(ZOrder::Forward),
            Command::SendBackward => self.reorders(ZOrder::Backward),
            Command::Flatten => self.flattens(),
            Command::Align(to) => {
                let batch = {
                    let scene = self.scene();
                    let chosen = self.editor.selection();
                    align::align(scene.document, chosen, |id| scene.world_bounds(id), to)
                };
                batch.is_some_and(|batch| self.does(batch, "align"))
            }
            Command::Distribute(along) => {
                let batch = {
                    let scene = self.scene();
                    let chosen = self.editor.selection();
                    align::distribute(scene.document, chosen, |id| scene.world_bounds(id), along)
                };
                batch.is_some_and(|batch| self.does(batch, "distribute"))
            }
            Command::Group => self.wraps(WrapKind::Group),
            Command::GroupWithContainer => self.wraps(WrapKind::Container),
            Command::Ungroup => self.unwraps(),
            Command::ToggleVisible if has_any => {
                let document = self.editor.document();
                let chosen = self.editor.selection().iter();
                let batch = chosen.filter_map(|id| {
                    let set = PropPatch {
                        active: Some(!document.node_active(id)?),
                        ..PropPatch::default()
                    };
                    let (id, set) = (id.clone(), Box::new(set));
                    Some(Mutation::Patch { id, set })
                });
                let batch = batch.collect();
                self.does(batch, as_is!("toggle visible"))
            }
            Command::Opacity(digit) if has_any => {
                let set = PropPatch {
                    opacity: Some(self.taps.resolve(digit, now)),
                    ..PropPatch::default()
                };
                self.sets(set, "opacity")
            }
            Command::ZoomIn => {
                stage.zoom_middle(2.);
                true
            }
            Command::ZoomOut => {
                stage.zoom_middle(0.5);
                true
            }
            Command::Zoom100 => {
                stage.zoom_middle(stage.scale().recip());
                true
            }
            Command::ZoomFit => self.goes_to(stage, &self.editor.document().children(None)),
            Command::ZoomSelection => {
                let chosen = self.editor.selection().to_vec();
                self.goes_to(stage, &chosen)
            }
            Command::ToggleRuler => {
                self.has_ruler = !self.has_ruler;
                self.hud.set_ruler(self.has_ruler);
                true
            }
            Command::ToggleUi => {
                self.is_alone = !self.is_alone;
                true
            }
            Command::TogglePixelGrid => {
                self.has_pixel_grid = !self.has_pixel_grid;
                true
            }
            Command::ToggleSnapPixelGrid => {
                let snap = &mut self.interpreter.snap;
                snap.pixel_grid = !snap.pixel_grid;
                true
            }
            Command::ToggleSnapGeometry => {
                let snap = &mut self.interpreter.snap;
                snap.geometry = !snap.geometry;
                true
            }
            // Keys of Grida's that do nothing on this canvas are kept from doing anything else.
            Command::Reserved(_) => true,
            _ => false,
        }
    }

    /// Whether this canvas can do it at all: Grida's own menu names more.
    pub fn knows(command: Command) -> bool {
        !matches!(
            command,
            Command::CopyAsPng
                | Command::CreateOutlines
                | Command::ToggleOutlineMode
                | Command::ToggleOutlineIgnoresClips
                | Command::SetPixelPreview(_)
                | Command::CyclePixelPreview
                | Command::PrevScene
                | Command::NextScene
                | Command::Reserved(_)
        )
    }

    fn chooses(&mut self, ids: Vec<Id>) -> bool {
        let has_any = !ids.is_empty();
        if has_any {
            self.editor.set_selection(ids);
        }
        has_any
    }

    /// Chooses `ids` and brings them into sight.
    fn shows(&mut self, stage: &mut Stage, ids: Vec<Id>) -> bool {
        let area = self.bounds(&ids).map(area_of);
        if let Some(area) = area {
            stage.reveal(area);
        }
        self.chooses(ids)
    }

    pub fn goes_to(&mut self, stage: &mut Stage, ids: &[Id]) -> bool {
        let area = self.bounds(ids).map(area_of);
        if let Some(area) = area {
            stage.look_at(area, MARGIN);
        }
        area.is_some()
    }

    /// The chosen nodes that stand under no other chosen one, the lowest first.
    fn outermost(&self) -> Vec<Id> {
        let document = self.editor.document();
        let chosen: HashSet<&Id> = self.editor.selection().iter().collect();
        let mut found = Vec::new();
        let mut unread = document.children(None);
        unread.reverse();
        while let Some(id) = unread.pop() {
            if chosen.contains(&id) {
                found.push(id);
                continue;
            }
            unread.extend(document.children(Some(&id)).into_iter().rev());
        }
        found
    }

    fn copy(&mut self) -> bool {
        let chosen = self.outermost();
        let copied = self.changes.copied(&chosen, self.editor.document());
        let words = copied.write().map(|file| STANDARD.encode(file));
        self.asks.extend(words.ok().map(Asks::Copy));
        true
    }

    fn delete(&mut self) -> bool {
        let batch = self
            .outermost()
            .into_iter()
            .map(|id| Mutation::Remove { id });
        let batch = batch.collect();
        let is_done = self.does(batch, "delete");
        if is_done {
            self.editor.set_selection(Vec::new());
        }
        is_done
    }

    fn steps_back(&mut self, stage: &Stage) -> bool {
        if self.menu.take().is_some() {
            return true;
        }
        if std::mem::take(&mut self.is_hand) || std::mem::take(&mut self.is_pen_armed) {
            return true;
        }
        if let Some(outcome) = self.tools.escape(&mut self.editor) {
            self.tool_did(outcome);
            return true;
        }
        if self.hud.gesture_active() {
            self.hud(HudEvent::Cancel, stage);
            return true;
        }
        let has_any = !self.editor.selection().is_empty();
        self.editor.set_selection(Vec::new());
        has_any
    }

    fn enters(&mut self) -> bool {
        let chosen = match self.editor.selection() {
            [id] if matches!(self.mode, EditMode::None) => id.clone(),
            _ => return false,
        };
        let has_an_inside = !matches!(
            dispatch_enter(&self.editor, &chosen),
            EnterDispatch::NotEnterable | EnterDispatch::ImagePaintSession(_)
        );
        if has_an_inside {
            self.enter(chosen);
        }
        has_an_inside
    }

    fn takes_pen(&mut self) -> bool {
        let chosen = match self.editor.selection() {
            [] => {
                self.takes_tool(Tool::Cursor);
                self.is_pen_armed = true;
                self.is_pen_held = true;
                return true;
            }
            [id] => id.clone(),
            _ => return false,
        };
        match dispatch_enter(&self.editor, &chosen) {
            EnterDispatch::Vector(id) => self.shape(id, VectorTool::Pen),
            EnterDispatch::FlattenThenVector(id) => self.flatten_and_shape(id, VectorTool::Pen),
            _ => {
                self.takes_tool(Tool::Cursor);
                self.editor.set_selection(Vec::new());
                self.is_pen_armed = true;
            }
        }
        self.is_pen_held = true;
        true
    }

    fn reorders(&mut self, to: ZOrder) -> bool {
        let order = arrange::reorder(self.editor.document(), self.editor.selection(), to);
        order.is_some_and(|(ids, parent, index)| {
            self.does(vec![Mutation::Move { ids, parent, index }], "reorder")
        })
    }

    /// Grida's model has no outline yet of an ellipse with a part cut out, and stops at one.
    pub(super) fn has_an_outline(&self, id: &Id) -> bool {
        let document = self.editor.document();
        let is_cut = || {
            let node = document.capture(id).map(|fragment| fragment.node);
            matches!(node, Some(grida::node::schema::Node::Ellipse(ellipse))
                if ellipse.angle.is_some_and(|angle| angle != 360.)
                    || ellipse.inner_radius.is_some_and(|radius| radius != 0.))
        };
        mode::flattenable(document, id)
            && !(document.node_kind(id) == Some(NodeKind::Ellipse) && is_cut())
    }

    fn flattens(&mut self) -> bool {
        let chosen = self.editor.selection().to_vec();
        let can =
            matches!(self.mode, EditMode::None) && chosen.iter().all(|id| self.has_an_outline(id));
        if !can {
            return false;
        }
        let mut minted = self.minted(&chosen);
        let mint = || minted.pop().unwrap_or_default();
        mode::flatten_selection(&mut self.editor, &chosen, mint, |_| None)
    }

    /// A new id for each parent the chosen nodes stand under.
    fn minted(&mut self, chosen: &[Id]) -> Vec<Id> {
        let count = self.editor.document().partition_selection(chosen).len();
        (0..count)
            .map(|_| self.tools.mint_id(&self.editor))
            .collect()
    }

    fn wraps(&mut self, kind: WrapKind) -> bool {
        let chosen = self.editor.selection().to_vec();
        let mut unused = self.minted(&chosen);
        let mut minted = Vec::new();
        let batch = {
            let scene = self.scene();
            let mint = || {
                let id = unused.pop().unwrap_or_default();
                minted.push(id.clone());
                id
            };
            let bounds = |id: &Id| scene.world_bounds(id);
            grouping::group(scene.document, &chosen, bounds, kind, mint)
        };
        let is_done = batch.is_some_and(|batch| self.does(batch, "group"));
        is_done && self.chooses(minted)
    }

    fn unwraps(&mut self) -> bool {
        let document = self.editor.document();
        let mut groups = self.outermost();
        groups.retain(|id| grouping::ungroup(document, id).is_some());
        // The last of its siblings goes first, so that the others' places among them still hold.
        groups.sort_by_cached_key(|id| {
            let parent = document.node_parent(id).flatten();
            let siblings = document.children(parent.as_ref());
            Reverse(siblings.iter().position(|sibling| sibling == id))
        });
        let mut batch = Vec::new();
        let mut freed = Vec::new();
        for id in &groups {
            freed.extend(document.children(Some(id)));
            batch.extend(grouping::ungroup(document, id).into_iter().flatten());
        }
        !batch.is_empty() && self.does(batch, "ungroup") && self.chooses(freed)
    }
}

fn area_of(bounds: Rectangle) -> Area {
    Area {
        at: [bounds.x, bounds.y],
        size: [bounds.width, bounds.height],
    }
}
