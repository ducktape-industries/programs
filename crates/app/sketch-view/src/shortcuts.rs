//! The shortcuts of a board, each heard while the paper holds the keyboard and nothing is open on it.
use crate::gesture::TOOLS;
use crate::*;
use view::{Div, Shortcut, Stateful, Words};

pub const SHORTCUTS: &[Shortcut] = &[
    SELECT, HAND, DRAW, ERASER, ARROW, TEXT, NOTE, RECTANGLE, ELLIPSE, DIAMOND, LINE, KEEP, WHOLE,
    DUPLICATE, ZOOM_IN, ZOOM_OUT,
];
pub const SELECT: Shortcut = tool("tool/select", Words::new("Select", "선택"), &["v"]);
pub const HAND: Shortcut = tool("tool/hand", Words::new("Hand", "손"), &["h"]);
pub const DRAW: Shortcut = tool("tool/draw", Words::new("Draw", "그리기"), &["d"]);
pub const ERASER: Shortcut = tool("tool/eraser", Words::new("Eraser", "지우개"), &["e"]);
pub const ARROW: Shortcut = tool("tool/arrow", Words::new("Arrow", "화살표"), &["a"]);
pub const TEXT: Shortcut = tool("tool/text", Words::new("Text", "글자"), &["t"]);
pub const NOTE: Shortcut = tool("tool/note", Words::new("Note", "메모"), &["n"]);
pub const RECTANGLE: Shortcut = tool("tool/rectangle", Words::new("Rectangle", "사각형"), &["r"]);
pub const ELLIPSE: Shortcut = tool("tool/ellipse", Words::new("Ellipse", "타원"), &["o"]);
pub const DIAMOND: Shortcut = tool("tool/diamond", Words::new("Diamond", "마름모"), &[]);
pub const LINE: Shortcut = tool("tool/line", Words::new("Line", "선"), &["l"]);
pub const KEEP: Shortcut = tool(
    "tool/keep",
    Words::new("Keep the tool", "도구 계속 쓰기"),
    &["q"],
);
pub const WHOLE: Shortcut = tool(
    "zoom/whole",
    Words::new("See the whole drawing", "그림 전체 보기"),
    &["!"],
);
pub const ZOOM_IN: Shortcut = tool("zoom/in", Words::new("Zoom in", "확대"), &[]);
pub const ZOOM_OUT: Shortcut = tool("zoom/out", Words::new("Zoom out", "축소"), &[]);
pub const DUPLICATE: Shortcut = tool(
    "duplicate",
    Words::new("Duplicate", "복제"),
    &["secondary-d"],
);

const fn tool(id: &'static str, name: Words, keys: &'static [&'static str]) -> Shortcut {
    Shortcut::new(id, name, keys).while_not_typing()
}

impl Sketches {
    pub fn hears_shortcuts(&self, paper: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let does = |act: fn(&mut Self, &mut Context<Self>)| {
            cx.listener(move |v: &mut Self, _: &KeyDownEvent, _, cx| {
                if v.editor.panel.is_none() {
                    act(v, cx);
                    cx.notify();
                }
            })
        };
        let paper = TOOLS.iter().fold(paper, |paper, &(tool, _, shortcut)| {
            let picks = cx.listener(move |v: &mut Self, _: &KeyDownEvent, _, cx| {
                if v.editor.panel.is_none() {
                    v.editor.select_tool(tool);
                    cx.notify();
                }
            });
            paper.on_own_shortcut(shortcut, picks)
        });
        paper
            .on_own_shortcut(
                KEEP,
                does(|v, _| v.editor.hand.locked = !v.editor.hand.locked),
            )
            .on_own_shortcut(WHOLE, does(|v, _| v.editor.fit_to(None)))
            .on_own_shortcut(ZOOM_IN, does(|v, _| v.editor.lens.zoom(2.)))
            .on_own_shortcut(ZOOM_OUT, does(|v, _| v.editor.lens.zoom(0.5)))
            .on_own_shortcut(DUPLICATE, does(Self::duplicate))
    }

    pub fn duplicate(&mut self, cx: &mut Context<Self>) {
        self.copy();
        self.paste(cx);
    }
}
