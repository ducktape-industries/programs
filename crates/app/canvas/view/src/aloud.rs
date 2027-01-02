//! A canvas by keys and by ear: the drawing the arrows step through, and what a screen reader hears of
//! a drawing that is only pixels, the words written on it.
use super::*;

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
                    view.keys_go_back(window);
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
