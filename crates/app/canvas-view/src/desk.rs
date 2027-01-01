//! The desk a canvas is edited on: its paper with Grida's editor under the hand, the layers at one
//! side, what the chosen of them have at the other, the tools over it. What was edited goes to the
//! file's store as soon as the hand is done with it, and what others saved comes in from there.
mod chooser;
mod colour;
mod hands;
mod layers;
mod pictures;
mod properties;
mod tools;

use std::collections::BTreeSet;

use view::methods::{ClipboardFiles, ClipboardWrite, HostRandom};

use super::*;
use crate::drawing::Typed;
use crate::editor::{Asks, Editing};
use crate::paper::{put_at, shown_without, stands};

const PAPER: &str = "canvas/desk-paper";
const WORDS: &str = "canvas/words";
const MENU: &str = "canvas/menu";

/// How many bytes tell the nodes made here from every other editor's.
const STEM: u32 = 6;

pub struct Desk {
    editing: Editing,
    /// Which of the store's documents was last taken in.
    turn: u64,
    layers: layers::Layers,
    fields: properties::Fields,
    popup: Option<Popup>,
    coming: pictures::Coming,
    /// The item the arrows are on in the menu that is open.
    lit: usize,
    /// Whether a button is down on the paper.
    is_pressed: bool,
    is_typing: bool,
    _stemmed: Task<()>,
}

/// What stands over the desk.
enum Popup {
    /// The choices of a fact.
    Choices(properties::Choices),
    Colour(colour::Picker),
    Picture(Box<chooser::Chooser>),
}

impl Desk {
    /// Draws what is edited as an app shows it that sets the letters of a picture, or doesn't.
    pub fn sets_letters(&mut self, sets_letters: bool) {
        self.editing.sets_letters(sets_letters);
    }
}

impl Canvas {
    pub fn opens_the_desk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.files.get(&self.path).map(|held| &held.store) else {
            return;
        };
        let Some(drawn) = &self.drawn else {
            return;
        };
        let frames = store.frames();
        let wanted = self.frame.as_ref();
        let wanted = wanted.and_then(|id| frames.iter().find(|frame| frame.id == *id));
        let scene = wanted.or(frames.first()).map(|frame| &frame.scene);
        let Some(scene) = scene.or(drawn.document.scene_ids().first()) else {
            return;
        };
        let Some(editing) = Editing::open(drawn, scene) else {
            return;
        };
        let random = cx.host().ask::<HostRandom>(STEM);
        let stemmed = cx.land(random, |view: &mut Canvas, drawn, cx| match drawn {
            Ok(drawn) => {
                if let Some(desk) = &mut view.desk {
                    let stem = drawn.iter().map(|byte| format!("{byte:02x}"));
                    desk.editing.stem(stem.collect());
                }
                view.saves(cx);
            }
            Err(refusal) => {
                cx.log_refused("a name for what is drawn here", &refusal);
                view.closes_the_desk(cx);
            }
        });
        self.desk = Some(Desk {
            editing,
            turn: store.turn(),
            layers: layers::Layers::default(),
            fields: properties::Fields::default(),
            popup: None,
            coming: pictures::Coming::default(),
            lit: 0,
            is_pressed: false,
            is_typing: false,
            _stemmed: stemmed,
        });
        window.focus(PAPER);
        cx.notify();
    }

    /// Leaves the desk with all that was edited on it given to the store.
    pub fn closes_the_desk(&mut self, cx: &mut Context<Self>) {
        let Some(desk) = &mut self.desk else {
            return;
        };
        desk.takes_typed();
        desk.editing.lets_go(&self.stage);
        desk.puts_what_came(&self.stage);
        self.saves(cx);
        let drawn = self.desk.take().and_then(|desk| desk.editing.drawn());
        self.drawn = drawn.or(self.drawn.take());
        self.lay_out(cx);
        cx.notify();
    }

    /// Gives the store what was edited since the last time, once the hand is done with it.
    fn saves(&mut self, cx: &mut Context<Self>) {
        let edited = self.desk.as_mut().and_then(|desk| desk.editing.edited());
        if let Some(edit) = edited {
            let path = self.path.clone();
            self.step(&path, Input::Edited(edit), cx);
        }
    }

    /// Takes in what others saved, once the hand is done with its own.
    pub fn takes_in(&mut self) {
        let Some(store) = self.files.get(&self.path).map(|held| &held.store) else {
            return;
        };
        let (Some(desk), Some(document)) = (&mut self.desk, store.document()) else {
            return;
        };
        if desk.turn != store.turn() && desk.editing.take_in(document) {
            desk.turn = store.turn();
        }
    }

    /// Does `act` on the desk, then carries out what it asks for and saves what it edited.
    fn acts<R>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Desk, &mut Stage) -> R,
    ) -> Option<R> {
        let desk = self.desk.as_mut()?;
        let done = act(desk, &mut self.stage);
        desk.puts_what_came(&self.stage);
        for asks in desk.editing.asks() {
            self.asks(asks, cx);
        }
        self.saves(cx);
        self.takes_in();
        cx.notify();
        Some(done)
    }

    fn asks(&self, asks: Asks, cx: &mut Context<Self>) {
        let asked = match asks {
            Asks::Copy(words) => {
                let copied = cx.host().ask::<ClipboardWrite>(words);
                cx.land(copied, |_: &mut Canvas, copied, cx| {
                    if let Err(refusal) = copied {
                        cx.log_refused("a copy to the clipboard", &refusal);
                    }
                })
            }
            Asks::Paste => {
                let pasted = cx.host().ask::<ClipboardFiles>(());
                cx.land(pasted, Canvas::pasted)
            }
        };
        asked.detach();
    }

    pub fn edits(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let kept = self.kept(window, cx);
        let head = self.desk_head(&ladder, cx);
        let is_alone = self.desk.as_ref().is_some_and(|desk| desk.editing.is_alone);
        let has_sides = !ladder.narrow && !is_alone;
        let layers = has_sides.then(|| self.layers(&ladder, cx));
        let properties = has_sides.then(|| self.properties(&ladder, cx));
        let tools = (!is_alone).then(|| self.tools(&ladder, cx));
        let foot = div()
            .absolute()
            .bottom(design::space::MD)
            .left(design::space::SM)
            .right(design::space::SM)
            .flex()
            .flex_col()
            .items_center()
            .gap(design::space::SM)
            .children(self.said_of_pictures(&ladder, cx))
            .children(tools);
        let popup = self.popup(&ladder, cx);
        let paper = self.desk_paper(window, cx);
        let middle = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .children(paper)
            .child(foot);
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .children(layers)
            .child(middle)
            .children(properties);
        let page = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .child(head)
            .child(body)
            .children(kept);
        let shuts = cx.listener(|view: &mut Canvas, _: &(), window, cx| {
            view.shuts_the_popup(window, cx);
        });
        view::modal_overlay("canvas/desk", say!(actions), page, popup)
            .on_dismiss(shuts)
            .into_any_element()
    }

    fn desk_head(&self, ladder: &design::Ladder, cx: &mut Context<Self>) -> Div {
        let theme = *cx.global::<Theme>();
        let (name, take) = self.caption(file_of(&self.path), ladder, cx);
        let done = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.closes_the_desk(cx);
        });
        let done = design::button("canvas/done", say!(done), ladder, &theme, done);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::MD)
            .py(design::space::XS)
            .border_b_1()
            .border_color(theme.border)
            .child(name.flex_1())
            .children(take)
            .child(done)
    }

    /// The menu or the colour that is open over the desk.
    fn popup(&mut self, ladder: &design::Ladder, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = *cx.global::<Theme>();
        let desk = self.desk.as_ref()?;
        match &desk.popup {
            Some(Popup::Choices(choices)) => Some(
                choices
                    .drawn(desk.lit, ladder, &theme, cx)
                    .into_any_element(),
            ),
            Some(Popup::Colour(picker)) => Some(picker.drawn(&theme, cx)),
            Some(Popup::Picture(chooser)) => {
                let over_tools = self.over_tools(ladder, cx);
                Some(chooser.drawn(over_tools, ladder, &theme, cx))
            }
            None => {
                let (menu, at) = desk.editing.menu.as_ref()?;
                let at = self.stage.in_window(*at);
                Some(tools::menu(menu, at, desk.lit, ladder, &theme, cx).into_any_element())
            }
        }
    }

    fn opens_popup(
        &mut self,
        popup: Popup,
        lit: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(desk) = &mut self.desk {
            desk.takes_typed();
            desk.popup = Some(popup);
            desk.lit = lit;
            window.focus(MENU);
            cx.notify();
        }
    }

    fn shuts_the_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.acts(cx, |desk, _| {
            desk.editing.menu = None;
            if matches!(desk.popup.take(), Some(Popup::Colour(_))) {
                desk.editing.keeps_tried();
            }
        });
        window.focus(PAPER);
    }

    /// The frames in sight with what is drawn over them, and the text being typed where it stands.
    fn desk_paper(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = *cx.global::<Theme>();
        let Some(desk) = &mut self.desk else {
            return Vec::new();
        };
        let typed = desk.editing.words.as_ref();
        let typed = typed.map(|words| (words.id.clone(), words.field.clone()));
        let background = desk.editing.editor.background_color();
        let mut words = None;
        let scene = desk.editing.scene();
        let roots = scene.roots_seen(&self.stage);
        let drawings: Vec<_> = (roots.iter())
            .filter_map(|root| {
                let drawing = scene.drawing(root)?;
                let area = drawing.area()?;
                Some((root.as_str(), drawing, area))
            })
            .collect();
        let frames: Vec<_> = (drawings.iter())
            .map(|(root, _, area)| (*root, *area))
            .collect();
        let stands_as = self.stage.shows(&frames);
        let mut shown = Vec::new();
        let mut left_out = BTreeSet::new();
        for (index, stands_as) in stands_as.into_iter().enumerate() {
            let (root, drawing, area) = &drawings[index];
            let Some((stands_as, at)) = stands_as.zip(self.stage.seen(*area)) else {
                continue;
            };
            let typed = typed.as_ref().filter(|(id, _)| drawing.holds(id));
            if let Some((id, field)) = typed {
                let typed = Typed {
                    words: &field.text(),
                    field: Textarea::new(WORDS, field, say!(text)).into_any_element(),
                };
                let over = drawing.lettered(id, self.stage.scale(), typed);
                words = over.map(|over| put_at(at, over));
            }
            let hides = typed.map(|(id, _)| id.clone());
            let before = drawings[..index].iter().map(|(_, drawing, _)| drawing);
            let beneath = drawing.lies_on(background, before);
            left_out.extend(drawing.left_out(&beneath));
            shown.push(stands(root, drawing, stands_as, hides, beneath));
        }
        let left_out = shown_without(left_out, &theme);
        let cursor = hands::pointer(desk.editing.cursor());
        let has_any = !desk.editing.editor.selection().is_empty();
        let chrome = desk.editing.chrome(&self.stage, &theme);
        let paper = self.under_the_hand(PAPER, shown, cx);
        let paper = paper
            .when_some(background, |paper, colour| {
                paper.bg(crate::drawing::color(colour))
            })
            .children(chrome)
            .children(left_out)
            .cursor(cursor);
        let paper = hands::heard(paper, has_any, cx);
        let paper = self.takes_files(paper, cx).into_any_element();
        let words = words.map(|words| hands::typed(words, cx));
        if let Some(desk) = &mut self.desk {
            let is_typing = desk.editing.words.is_some();
            let was_typing = std::mem::replace(&mut desk.is_typing, is_typing);
            if is_typing && !was_typing {
                window.focus(WORDS);
            }
        }
        [Some(paper), words].into_iter().flatten().collect()
    }
}
