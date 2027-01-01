//! A canvas while it is edited: Grida's own editor over the document's scene, and the hands and keys
//! that reach it, taken in turn by the text being typed, the paper being moved, the outline or
//! gradient being shaped, the tool in hand, and else by what is chosen on the canvas.
mod chrome;
mod commands;
pub mod facts;
pub mod photos;
pub mod sheet;

use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use canvas_document::changes::{Changes, given};
use canvas_document::fields;
use grida::math2::rect::{self, Rectangle};
use grida_editor::document::{Id, Mutation, PropPatch, polyline_network};
use grida_editor::editor::{Editor, Recording};
use grida_editor::history::Origin;
use grida_editor::hud::{self, Hud, HudEvent, HudScene as _};
use grida_editor::interpret::{self, InterpretScene as _, Interpreter};
use grida_editor::keys::{self, KeyCode, OpacityTaps, Platform};
use grida_editor::menu::{self, Menu};
use grida_editor::mode::{EditMode, EnterDispatch, dispatch_enter, flatten_to_vector};
use grida_editor::paint_session::gradient::mode::{GradientSession, PaintTarget};
use grida_editor::tool::{self, Tool, ToolMachine, ToolOutcome};
use grida_editor::vector::mode::{EscapeStep, VecMods, VectorMode, VectorTool};
use grida_editor::vector::ops::Mirroring;
use view::TextField;

use crate::document::{Document, Edit};
use crate::drawing::{Drawing, Drawn};
use crate::stage::Stage;
use sheet::{Scene, Sheet};

/// The keys held beside a press or another key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
    /// The Mac's command key.
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Primary,
    Secondary,
    Middle,
}

/// What a key held down makes of the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hold {
    Hand,
    Zoom,
}

/// Whether all in a frame goes by the same id in the editor as in the document, so that a drawing of
/// the one is a drawing of the other.
fn goes_by_one_id((id, drawing): &(Id, Option<Drawing>)) -> bool {
    let holds = drawing.iter().flat_map(Drawing::names);
    holds.chain([id]).all(|name| given(name) == *name)
}

/// The words of one text, being typed.
pub struct Words {
    pub id: Id,
    pub field: TextField,
}

/// What an editor cannot do by itself.
#[derive(Debug, PartialEq)]
pub enum Asks {
    /// Words for the clipboard.
    Copy(String),
    /// What the clipboard has.
    Paste,
}

pub struct Editing {
    pub editor: Editor,
    pub tools: ToolMachine,
    pub mode: EditMode,
    pub words: Option<Words>,
    /// The menu a second button opened, and where on the paper.
    pub menu: Option<(Menu, [f32; 2])>,
    pub has_ruler: bool,
    pub has_pixel_grid: bool,
    /// Whether only the canvas is shown, without the panels beside it.
    pub is_alone: bool,
    sheet: Sheet,
    changes: Changes,
    hud: Hud,
    interpreter: Interpreter,
    taps: OpacityTaps,
    hold: Option<Hold>,
    is_hand: bool,
    is_pen_armed: bool,
    is_pen_held: bool,
    /// Where the pointer was when it last moved the paper.
    moves_from: Option<[f32; 2]>,
    /// Where the pointer is on the paper.
    pointer: [f32; 2],
    held: Held,
    /// Grida tells a second press in a row by its clock, so this one moves on with each first press.
    clock: u64,
    asks: Vec<Asks>,
}

impl Editing {
    /// One scene of the document `drawn` is of, which begins with the frames of it drawn already.
    pub fn open(drawn: &Drawn, scene: &str) -> Option<Editing> {
        let (mut editor, changes) = Changes::open(&drawn.document, scene)?;
        let stand = drawn.document.children(scene).iter();
        let frames = stand.filter_map(|id| drawn.frames.get_key_value(id));
        let frames = frames.map(|(id, frame)| (id.clone(), frame.clone()));
        let frames = frames.filter(goes_by_one_id);
        let pictures = Rc::clone(&drawn.pictures);
        let sheet = Sheet::new(editor.document(), frames, pictures, changes.locked());
        let _ = editor.take_damage();
        Some(Editing {
            editor,
            tools: ToolMachine::new(),
            mode: EditMode::None,
            words: None,
            menu: None,
            has_ruler: false,
            has_pixel_grid: true,
            is_alone: false,
            sheet,
            changes,
            hud: Hud::new(),
            interpreter: Interpreter::new(),
            taps: OpacityTaps::default(),
            hold: None,
            is_hand: false,
            is_pen_armed: false,
            is_pen_held: false,
            moves_from: None,
            pointer: [0., 0.],
            held: Held::default(),
            clock: 0,
            asks: Vec::new(),
        })
    }

    /// The document as it was edited here with the frames drawn of it, and none where something
    /// was edited that the document has not been told.
    pub fn drawn(self) -> Option<Drawn> {
        let document = Rc::new(self.changes.draft().clone());
        let (frames, pictures) = self.sheet.drawn();
        self.changes.is_empty().then(|| Drawn {
            document,
            pictures,
            frames: frames.filter(goes_by_one_id).collect(),
        })
    }

    pub fn scene(&self) -> Scene<'_> {
        Scene {
            sheet: &self.sheet,
            document: self.editor.document(),
        }
    }

    pub fn asks(&mut self) -> Vec<Asks> {
        std::mem::take(&mut self.asks)
    }

    /// Takes what tells the nodes made here from every other editor's.
    pub fn stem(&mut self, stem: String) {
        self.changes.stem(stem);
    }

    /// Whether a hand is in the middle of something: what it does is told once it is done.
    pub fn is_busy(&self) -> bool {
        self.editor.gesture_mark().is_some() || self.words.is_some()
    }

    /// What was edited since the last time.
    pub fn edited(&mut self) -> Option<Edit> {
        match self.is_busy() {
            true => None,
            false => self.changes.take(&self.editor),
        }
    }

    /// Takes in what others saved, and says whether it did: not while the hand is in the middle of
    /// something.
    pub fn take_in(&mut self, shown: &Document) -> bool {
        if self.is_busy() || !self.changes.is_empty() {
            return false;
        }
        if self.changes.draft() == shown {
            return true;
        }
        self.changes.take_in(shown, &mut self.editor);
        let pictures = self.changes.pictures();
        self.sheet.furnish(pictures, self.changes.locked());
        self.settle();
        true
    }

    /// Draws anew what an app that sets the letters of a picture, or doesn't, shows otherwise.
    pub fn sets_letters(&mut self, sets_letters: bool) {
        self.sheet.takes(self.changes.pictures(), sets_letters);
    }

    /// What Grida's editor left to be shown anew is.
    pub fn settle(&mut self) {
        let damage = self.editor.take_damage();
        self.sheet.touch(self.editor.document(), &damage);
        self.hud.set_guides(self.editor.guides());
        if self.hud.selection() != self.editor.selection() {
            self.hud.set_selection(self.editor.selection());
        }
        let is_over = match &mut self.mode {
            EditMode::Vector(mode) => !mode.reconcile(&self.editor),
            EditMode::Gradient(session) => !session.reconcile(&self.editor),
            EditMode::None | EditMode::Text { .. } => false,
        };
        if is_over && let EditMode::Gradient(session) = std::mem::take(&mut self.mode) {
            session.exit(&mut self.editor);
        }
        let is_gone = |words: &Words| !self.editor.document().contains(&words.id);
        if self.words.as_ref().is_some_and(is_gone) {
            self.words = None;
            self.tools = ToolMachine::new();
        }
    }

    pub fn cursor(&self) -> Cursor {
        let is_shaping = matches!(self.mode, EditMode::Vector(_));
        if self.moves_from.is_some() {
            return Cursor::Closed;
        }
        match self.hold {
            _ if self.is_hand => Cursor::Open,
            Some(Hold::Hand) => Cursor::Open,
            Some(Hold::Zoom) => Cursor::Zoom,
            None if self.is_pen_armed => Cursor::Cross,
            None if self.tools.tool() != Tool::Cursor => Cursor::Cross,
            None if is_shaping => Cursor::Over(hud::HudCursor::Default),
            None => Cursor::Over(self.hud.cursor()),
        }
    }

    /// Whether the hand moves the paper.
    pub fn is_hand(&self) -> bool {
        self.is_hand
    }

    pub fn is_pen(&self) -> bool {
        let is_drawing =
            matches!(&self.mode, EditMode::Vector(mode) if mode.tool() == VectorTool::Pen);
        self.is_pen_armed || is_drawing
    }
}

/// What the pointer looks like over the paper.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cursor {
    Open,
    Closed,
    Zoom,
    Cross,
    Over(hud::HudCursor),
}

/// The pointer.
impl Editing {
    pub fn holds(&mut self, held: Held, stage: &Stage) {
        if self.held == held {
            return;
        }
        self.held = held;
        if self.words.is_none() {
            let modifiers = self.modifiers();
            self.hud(HudEvent::ModifiersChanged { modifiers }, stage);
        }
        self.settle();
    }

    fn modifiers(&self) -> hud::Modifiers {
        hud::Modifiers {
            shift: self.held.shift,
            alt: self.held.alt,
            meta: self.held.meta,
            ctrl: self.held.control,
        }
    }

    fn vector_mods(&self) -> VecMods {
        VecMods {
            shift: self.held.shift,
            keep_projecting: self.is_pen_held,
            bend: self.held.meta,
            mirroring: match self.held.alt {
                true => Mirroring::None,
                false => Mirroring::Auto,
            },
        }
    }

    fn hud(&mut self, event: HudEvent, stage: &Stage) {
        self.hud.set_view(stage.view());
        let response = {
            let scene = Scene {
                sheet: &self.sheet,
                document: self.editor.document(),
            };
            self.hud.dispatch(event, &scene, self.clock)
        };
        for intent in &response.intents {
            let mut facts = interpret::facts_for(intent, &self.scene());
            // What a thing may snap to is what the hand that moves it sees. Grida tries every pair of
            // them against every other, for distances that are the same.
            facts
                .snap_anchors
                .retain(|anchor| sheet::meets(anchor, &stage.seen_box()));
            facts.zoom = stage.scale();
            facts.snap_disabled = self.held.control;
            if self.has_ruler {
                facts.snap_guides = self.editor.guides().to_vec();
            }
            let outcome = (self.interpreter).apply(&mut self.editor, intent, &facts);
            if let Some(id) = outcome.enter_content_edit {
                self.enter(id);
            }
            // A node under a drag is where the drag has put it for what is asked of it next.
            let damage = self.editor.take_damage();
            self.sheet.touch(self.editor.document(), &damage);
        }
    }

    pub fn moved(&mut self, stage: &mut Stage, at: [f32; 2]) {
        self.pointer = at;
        if self.words.is_some() {
            return;
        }
        if let Some(from) = self.moves_from {
            stage.pan([at[0] - from[0], at[1] - from[1]]);
            self.moves_from = Some(at);
            return;
        }
        let on_canvas = stage.on_canvas(at);
        let zoom = stage.scale();
        let mods = self.vector_mods();
        match &mut self.mode {
            EditMode::Vector(mode) => {
                mode.pointer_move(&mut self.editor, on_canvas, at, zoom, mods);
            }
            EditMode::Gradient(session) => {
                session.pointer_move(&mut self.editor, on_canvas, zoom);
            }
            _ if self.tools.wants_pointer() => {
                let outcome = self.tools.pointer_move(&mut self.editor, on_canvas, at);
                self.tool_did(outcome);
            }
            _ => self.hud(HudEvent::PointerMove { screen: at }, stage),
        }
        self.settle();
    }

    /// `presses`: how many in a row this one makes, as the person's own computer counts them.
    pub fn pressed(&mut self, stage: &mut Stage, at: [f32; 2], button: Button, presses: usize) {
        self.pointer = at;
        if presses < 2 {
            self.clock += hud::CLICK_WINDOW_MS + 1;
        }
        self.menu = None;
        if self.words.is_some() {
            self.finish_words();
            // The press that ends the typing is spent on it, as one beside a menu is.
            return;
        }
        let moves_paper = self.is_hand || self.hold == Some(Hold::Hand);
        let on_canvas = stage.on_canvas(at);
        match button {
            Button::Middle => self.moves_from = Some(at),
            Button::Primary if moves_paper => self.moves_from = Some(at),
            Button::Primary if self.hold == Some(Hold::Zoom) => {
                let factor = if self.held.alt { 0.5 } else { 2. };
                stage.zoom_at(at, factor);
            }
            Button::Secondary => self.opens_menu(on_canvas, at),
            Button::Primary if self.is_pen_armed => self.pen_starts(on_canvas),
            Button::Primary => self.press(stage, at, on_canvas),
        }
        self.settle();
    }

    fn press(&mut self, stage: &Stage, at: [f32; 2], on_canvas: [f32; 2]) {
        let now = self.clock;
        let zoom = stage.scale();
        let mods = self.vector_mods();
        let is_left = match &mut self.mode {
            EditMode::Vector(mode) => {
                mode.pointer_down(&mut self.editor, on_canvas, at, zoom, now, mods)
                    .exit_requested
            }
            EditMode::Gradient(session) => {
                session
                    .pointer_down(&mut self.editor, on_canvas, at, zoom, now)
                    .exit_requested
            }
            _ if self.tools.wants_pointer() => {
                let outcome = self.tools.pointer_down(&mut self.editor, on_canvas, at);
                self.tool_did(outcome);
                false
            }
            _ => {
                let event = HudEvent::PointerDown {
                    screen: at,
                    button: hud::PointerButton::Primary,
                    modifiers: self.modifiers(),
                };
                self.hud(event, stage);
                false
            }
        };
        if is_left {
            self.leave_mode();
        }
    }

    pub fn released(&mut self, stage: &Stage, at: [f32; 2]) {
        self.pointer = at;
        if self.words.is_some() || self.moves_from.take().is_some() {
            return;
        }
        let on_canvas = stage.on_canvas(at);
        match &mut self.mode {
            EditMode::Vector(mode) => {
                mode.pointer_up(&mut self.editor, on_canvas);
            }
            EditMode::Gradient(session) => {
                session.pointer_up(&mut self.editor, on_canvas, stage.scale());
            }
            _ if self.tools.wants_pointer() => {
                let outcome = self.tools.pointer_up(&mut self.editor, on_canvas);
                self.tool_did(outcome);
            }
            _ => {
                let event = HudEvent::PointerUp {
                    screen: at,
                    button: hud::PointerButton::Primary,
                    modifiers: self.modifiers(),
                };
                self.hud(event, stage);
            }
        }
        self.settle();
    }

    fn opens_menu(&mut self, on_canvas: [f32; 2], at: [f32; 2]) {
        let is_free = matches!(self.mode, EditMode::None)
            && !self.tools.pointer_busy()
            && !self.hud.gesture_active();
        if !is_free {
            return;
        }
        let hit = self.scene().pick(on_canvas);
        if let Some(chosen) = menu::retarget(self.editor.selection(), hit.as_ref()) {
            self.editor.set_selection(chosen);
        }
        let menu = menu::canvas_menu(self.editor.document(), self.editor.selection());
        self.menu = Some((menu, at));
    }

    fn pen_starts(&mut self, on_canvas: [f32; 2]) {
        self.is_pen_armed = false;
        let depth = self.editor.history_len();
        let id = self.tools.mint_id(&self.editor);
        let network = polyline_network(&[(0., 0.)]);
        let fragment = tool::vector_fragment(id.clone(), as_is!("Vector"), on_canvas, network);
        let insert = Mutation::Insert {
            parent: None,
            index: self.editor.children(None).len(),
            fragment: Box::new(fragment),
        };
        if self.does(vec![insert], "vector.pen") {
            self.leave_mode();
            let mode = VectorMode::enter_created(&self.editor, id, depth, 0);
            self.mode = mode.map_or(EditMode::None, |mode| EditMode::Vector(Box::new(mode)));
        }
    }
}

/// What is inside a node: its outline, its gradient, its words.
impl Editing {
    fn tool_did(&mut self, outcome: ToolOutcome) {
        if let Some(chosen) = outcome.select {
            self.editor.set_selection(chosen);
        }
        if let Some(id) = outcome.enter_text_edit {
            self.types(id);
        }
    }

    fn types(&mut self, id: Id) {
        match self.editor.node_text(&id) {
            Some(words) => {
                self.words = Some(Words {
                    id,
                    field: TextField::new(words),
                });
            }
            None => {
                let outcome = self.tools.finish_text(&mut self.editor, None);
                self.tool_did(outcome);
            }
        }
    }

    pub fn finish_words(&mut self) {
        let Some(words) = self.words.take() else {
            return;
        };
        let typed = words.field.text();
        let was = self.editor.node_text(&words.id);
        let typed = (was.as_ref() != Some(&typed)).then_some(typed);
        let outcome = self.tools.finish_text(&mut self.editor, typed);
        self.tool_did(outcome);
        self.settle();
    }

    fn enter(&mut self, id: Id) {
        match dispatch_enter(&self.editor, &id) {
            EnterDispatch::Text(id) => {
                self.leave_mode();
                self.editor.set_selection(vec![id.clone()]);
                self.tools
                    .begin_text_edit_existing(&mut self.editor, id.clone());
                self.types(id);
            }
            EnterDispatch::Vector(id) => self.shape(id, VectorTool::Cursor),
            EnterDispatch::FlattenThenVector(id) => self.flatten_and_shape(id, VectorTool::Cursor),
            EnterDispatch::ImagePaintSession(_) | EnterDispatch::NotEnterable => {
                self.editor.set_selection(vec![id]);
            }
        }
    }

    fn shape(&mut self, id: Id, tool: VectorTool) {
        self.leave_mode();
        if let Some(mut mode) = VectorMode::enter(&self.editor, id) {
            mode.set_tool(tool);
            self.mode = EditMode::Vector(Box::new(mode));
        }
    }

    /// Makes an outline of a shape and shapes it, where Grida knows the shape's outline.
    fn flatten_and_shape(&mut self, id: Id, tool: VectorTool) {
        if self.has_an_outline(&id) && flatten_to_vector(&mut self.editor, &id) {
            self.shape(id, tool);
        }
    }

    /// Shapes the gradient of one of a node's fills or strokes on the canvas.
    pub fn shape_gradient(&mut self, id: Id, target: PaintTarget, index: usize) {
        self.leave_mode();
        if let Some(session) = GradientSession::enter(&self.editor, id, target, index) {
            self.mode = EditMode::Gradient(Box::new(session));
        }
        self.settle();
    }

    /// Is done with the words and the insides of whatever is open.
    pub fn leaves(&mut self) {
        self.finish_words();
        self.leave_mode();
        self.settle();
    }

    /// Lets go of whatever the hand is in the middle of, keeping what was typed.
    pub fn lets_go(&mut self, stage: &Stage) {
        self.moves_from = None;
        self.finish_words();
        if let Some(outcome) = self.tools.escape(&mut self.editor) {
            self.tool_did(outcome);
        }
        if self.hud.gesture_active() {
            self.hud(HudEvent::Cancel, stage);
        }
        self.editor.abort_gesture();
        self.leaves();
    }

    /// Keeps what was only tried, as one step.
    pub fn keeps_tried(&mut self) {
        if self.editor.gesture_mark().is_some() {
            self.editor.commit_gesture(None);
        }
        self.settle();
    }

    pub fn leave_mode(&mut self) {
        match std::mem::take(&mut self.mode) {
            EditMode::Vector(mode) => {
                let left = mode.exit(&mut self.editor);
                let chosen = (!left.deleted).then_some(left.node);
                self.editor.set_selection(chosen.into_iter().collect());
            }
            EditMode::Gradient(session) => {
                let node = session.node().clone();
                session.exit(&mut self.editor);
                self.editor.set_selection(vec![node]);
            }
            EditMode::None | EditMode::Text { .. } => {}
        }
    }

    /// Does `batch` as one step an undo takes back.
    pub fn does(&mut self, batch: Vec<Mutation>, label: &str) -> bool {
        let label = Some(label.to_owned());
        let done = (self.editor).dispatch(batch, Origin::Local, Recording::Record { label });
        done.is_ok()
    }

    /// Sets the same of each chosen node.
    pub fn sets(&mut self, set: PropPatch, label: &str) -> bool {
        let chosen = self.editor.selection().iter();
        let batch = chosen.map(|id| Mutation::Patch {
            id: id.clone(),
            set: Box::new(set.clone()),
        });
        let batch = batch.collect();
        self.does(batch, label)
    }
}

/// The keyboard.
impl Editing {
    /// Takes a key, and says whether it was one of the canvas's.
    pub fn key(&mut self, stage: &mut Stage, code: KeyCode, platform: Platform, now: u64) -> bool {
        if self.words.is_some() {
            return false;
        }
        let mods = keys::Mods {
            shift: self.held.shift,
            alt: self.held.alt,
            ctrl: self.held.control,
            meta: self.held.meta,
        };
        let binding = keys::resolve(code, mods, platform);
        let is_of_the_mode = !binding.is_some_and(|binding| binding.focus_legal);
        let is_taken = is_of_the_mode && self.mode_key(code);
        if is_taken {
            self.settle();
            return true;
        }
        let Some(binding) = binding else {
            return false;
        };
        if binding.hold {
            self.hold = match binding.chain.first() {
                Some(grida_editor::command::Command::HandHold) => Some(Hold::Hand),
                Some(grida_editor::command::Command::ZoomHold) => Some(Hold::Zoom),
                _ => self.hold,
            };
            return true;
        }
        let chain = binding.chain.iter();
        let is_done = chain
            .copied()
            .any(|command| self.command(stage, command, now));
        self.settle();
        is_done
    }

    pub fn key_up(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('p') => self.is_pen_held = false,
            KeyCode::Char('z') if self.hold == Some(Hold::Zoom) => self.hold = None,
            KeyCode::Space if self.hold == Some(Hold::Hand) => self.hold = None,
            _ => {}
        }
    }

    fn mode_key(&mut self, code: KeyCode) -> bool {
        let editor = &mut self.editor;
        match &mut self.mode {
            EditMode::Vector(mode) => {
                let step = if self.held.shift { 10. } else { 1. };
                match code {
                    KeyCode::Escape => {
                        if mode.escape(editor) == EscapeStep::ExitRequested {
                            self.leave_mode();
                        }
                        true
                    }
                    KeyCode::ArrowLeft => mode.nudge(editor, -step, 0.),
                    KeyCode::ArrowRight => mode.nudge(editor, step, 0.),
                    KeyCode::ArrowUp => mode.nudge(editor, 0., -step),
                    KeyCode::ArrowDown => mode.nudge(editor, 0., step),
                    KeyCode::Char('v') => {
                        mode.set_tool(VectorTool::Cursor);
                        true
                    }
                    KeyCode::Char('p') if !self.held.shift => {
                        mode.set_tool(VectorTool::Pen);
                        self.is_pen_held = true;
                        true
                    }
                    // The tools that would leave the outline wait till it is left.
                    KeyCode::Char('r' | 'o' | 'y' | 'a' | 'f' | 't' | 'l' | 'k' | 'q') => true,
                    _ => false,
                }
            }
            EditMode::Gradient(session) => match code {
                KeyCode::Escape => {
                    self.leave_mode();
                    true
                }
                KeyCode::Delete | KeyCode::Backspace => session.delete_selected(editor),
                _ => false,
            },
            EditMode::None | EditMode::Text { .. } => false,
        }
    }

    pub fn takes_tool(&mut self, tool: Tool) {
        self.leave_mode();
        self.is_pen_armed = false;
        self.is_hand = false;
        self.tools.set_tool(tool);
        self.settle();
    }

    /// The box round some nodes, on the canvas.
    pub fn bounds(&self, ids: &[Id]) -> Option<Rectangle> {
        let scene = self.scene();
        let boxes: Vec<_> = (ids.iter())
            .filter_map(|id| scene.world_bounds(id))
            .collect();
        (!boxes.is_empty()).then(|| rect::union(&boxes))
    }

    /// Puts down what the clipboard had, a step beside where it was copied, or in the middle of what
    /// is seen where that place is out of sight. Says whether that was a part of a canvas.
    pub fn paste(&mut self, words: &str, stage: &Stage) -> bool {
        let file = STANDARD.decode(words.trim()).ok();
        let copied = file.and_then(|file| Document::read(&file, self.changes.draft()).ok());
        let Some(copied) = copied else {
            return false;
        };
        let roots = copied.scene_ids().iter().flat_map(|id| copied.children(id));
        let roots = roots.filter_map(|id| Some((id, copied.nodes.get(id)?)));
        let roots: Vec<(&String, [f32; 2])> = roots
            .map(|(id, node)| (id, fields::corner(node.record())))
            .collect();
        let corner = |axis: usize| {
            let places = roots.iter().map(|(_, at)| at[axis]);
            places.fold(f32::INFINITY, f32::min)
        };
        let from = [corner(0), corner(1)];
        let seen = stage.seen_area();
        let is_seen = (0..2).all(|axis| {
            let start = seen.at[axis];
            (start..start + seen.size[axis]).contains(&from[axis])
        });
        let by: [f32; 2] = match is_seen {
            true => [10., 10.],
            false => std::array::from_fn(|axis| seen.at[axis] + seen.size[axis] / 4. - from[axis]),
        };
        let mut chosen = Vec::new();
        let mut batch = Vec::new();
        let mut index = self.editor.children(None).len();
        for (root, at) in roots {
            let Some(fragment) = self.changes.pasted(&copied, root) else {
                continue;
            };
            let id = fragment.id.clone();
            chosen.push(id.clone());
            batch.push(Mutation::Insert {
                parent: None,
                index,
                fragment: Box::new(fragment),
            });
            let set = PropPatch {
                position: Some((at[0] + by[0], at[1] + by[1])),
                ..PropPatch::default()
            };
            let set = Box::new(set);
            batch.push(Mutation::Patch { id, set });
            index += 1;
        }
        if !copied.pictures.is_empty() {
            let pictures = self.changes.pictures();
            self.sheet.furnish(pictures, self.changes.locked());
        }
        if !batch.is_empty() && self.does(batch, "paste") {
            self.editor.set_selection(chosen);
        }
        self.settle();
        true
    }
}
