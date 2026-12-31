//! The canvases by keys and by ear: the list the arrows walk, the drawing the arrows step through,
//! and what a screen reader hears of a drawing that is only pixels, the words written on it.
use super::*;

pub const LIST: &str = "canvas/list-of";
pub const DRAWN: &str = "canvas/drawn";

pub fn place_of(at: usize, frames: &[Frame]) -> String {
    say!(
        at_of_frames_name,
        at = at + 1,
        frames = frames.len(),
        name = frames[at].name
    )
}

fn frames_named(file: String, frames: &[Frame]) -> String {
    let count = match frames.len() {
        1 => say!(n1_frame).to_owned(),
        count => say!(count_frames, count),
    };
    let names = frames.iter().map(|frame| frame.name.clone());
    design::heard([file, count].into_iter().chain(names))
}

impl Canvas {
    pub fn read_aloud(&mut self) {
        let file = file_of(&self.path);
        let Some(document) = self.on_screen().and_then(Store::document) else {
            self.words = file;
            return;
        };
        let frames = self.frames();
        let wanted = self.frame.as_ref();
        let at = wanted.and_then(|id| frames.iter().position(|frame| frame.id == *id));
        self.words = match at {
            Some(at) => {
                let words = document.words_on(&frames[at].id);
                design::heard([place_of(at, frames)].into_iter().chain(words))
            }
            None => frames_named(file, frames),
        };
    }

    pub fn canvases_list(
        &self,
        canvases: &[EntryInfo],
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, design::Rows) {
        let held = canvases.iter().map(|entry| {
            let path = entry.path.clone();
            let open = cx.listener(move |view: &mut Self, event: &ClickEvent, window, cx| {
                view.go_to(crate::canvas_at(&path), cx);
                let opened = !view.path.is_empty();
                if opened & matches!(event, ClickEvent::Keyboard(_)) {
                    window.focus(DRAWN);
                }
            });
            design::Presses::of(entry.path.clone()).press(open)
        });
        let held: Vec<_> = held.collect();
        let stands = cx.processor(|view: &mut Self, stand: design::Stand, _, cx| {
            view.stand = stand;
            cx.notify();
        });
        let list = design::options(LIST, say!(canvases), &self.stand, held, stands);
        design::partly(list, self.shelf.as_ref().is_some_and(Paged::goes_on))
    }

    pub fn keys_go_to_the_list(&self, window: &mut Window) {
        let shelf = self.shelf.as_ref();
        let is_drawn = shelf.is_some_and(|shelf| {
            let has_rows = shelf.is_loading() | !shelf.rows().is_empty();
            shelf.failed().is_none() & has_rows
        });
        if is_drawn {
            window.focus(LIST);
        }
    }

    pub fn drawn(&self, viewer: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let keys = cx.listener(|view: &mut Self, event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            match event.keystroke.key.as_str() {
                "left" => view.step_frame(-1, cx),
                "right" => view.step_frame(1, cx),
                "escape" => {
                    view.shelve(cx);
                    view.keys_go_to_the_list(window);
                }
                _ => {}
            }
        });
        div()
            .id(DRAWN)
            .role(Role::Group)
            .aria_label(self.words.clone())
            .focusable()
            .on_key_down(keys)
            .child(viewer)
    }
}
