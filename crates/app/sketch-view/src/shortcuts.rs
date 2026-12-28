//! The shortcuts of a board, each heard while the paper holds the keyboard and nothing is open on it.
use crate::gesture::TOOLS;
use crate::*;
use view::{Div, Shortcut, Stateful, Words};

pub const SHORTCUTS: &[Shortcut] = &[
    SELECT, HAND, DRAW, ERASER, ARROW, TEXT, NOTE, RECTANGLE, ELLIPSE, DIAMOND, LINE, KEEP, WHOLE,
    DUPLICATE, ZOOM_IN, ZOOM_OUT,
];
pub const SELECT: Shortcut = tool("tool/select", crate::sentences::select, &["v"]);
pub const HAND: Shortcut = tool("tool/hand", crate::sentences::hand, &["h"]);
pub const DRAW: Shortcut = tool("tool/draw", crate::sentences::draw, &["d"]);
pub const ERASER: Shortcut = tool("tool/eraser", crate::sentences::eraser, &["e"]);
pub const ARROW: Shortcut = tool("tool/arrow", crate::sentences::arrow, &["a"]);
pub const TEXT: Shortcut = tool("tool/text", crate::sentences::text, &["t"]);
pub const NOTE: Shortcut = tool("tool/note", crate::sentences::note, &["n"]);
pub const RECTANGLE: Shortcut = tool("tool/rectangle", crate::sentences::rectangle, &["r"]);
pub const ELLIPSE: Shortcut = tool("tool/ellipse", crate::sentences::ellipse, &["o"]);
pub const DIAMOND: Shortcut = tool("tool/diamond", crate::sentences::diamond, &[]);
pub const LINE: Shortcut = tool("tool/line", crate::sentences::line, &["l"]);
pub const KEEP: Shortcut = tool("tool/keep", crate::sentences::keep_tool, &["q"]);
pub const WHOLE: Shortcut = tool("zoom/whole", crate::sentences::see_whole_drawing, &["!"]);
pub const ZOOM_IN: Shortcut = tool("zoom/in", crate::sentences::zoom_in, &[]);
pub const ZOOM_OUT: Shortcut = tool("zoom/out", crate::sentences::zoom_out, &[]);
pub const DUPLICATE: Shortcut = tool("duplicate", crate::sentences::duplicate, &["secondary-d"]);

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
