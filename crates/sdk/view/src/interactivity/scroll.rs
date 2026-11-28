//! gpui's handle on a div that scrolls, tracked by the div's whole path: it moves the div as the
//! last frame drew it, and a move asked before any frame drew it goes with the first that does.
use crate::{slots, wire};
use gpui::{Pixels, Point};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Default)]
pub struct ScrollHandle(Rc<RefCell<Drawn>>);

#[derive(Default)]
enum Drawn {
    #[default]
    Not,
    Asked(Move),
    At {
        slots: slots::Context,
        path: wire::WidgetTarget,
    },
}

#[derive(Clone, Copy)]
enum Move {
    End,
    Offset { x: f32, y: f32 },
}

impl Move {
    fn command(self, target: wire::WidgetTarget) -> wire::WidgetCommand {
        match self {
            Move::End => wire::WidgetCommand::SnapEnd { target },
            Move::Offset { x, y } => wire::WidgetCommand::ScrollTo { target, x, y },
        }
    }
}

impl std::fmt::Debug for ScrollHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = match &*self.0.borrow() {
            Drawn::At { path, .. } => Some(path.clone()),
            Drawn::Not | Drawn::Asked(_) => None,
        };
        f.debug_tuple("ScrollHandle").field(&path).finish()
    }
}

impl ScrollHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scroll_to_bottom(&self) {
        self.send(Move::End);
    }

    pub fn set_offset(&self, offset: Point<Pixels>) {
        self.send(Move::Offset {
            x: -f32::from(offset.x),
            y: -f32::from(offset.y),
        });
    }

    fn send(&self, asked: Move) {
        let mut drawn = self.0.borrow_mut();
        if let Drawn::At { slots, path } = &*drawn {
            return slots::widget(slots, asked.command(path.clone()));
        }
        *drawn = Drawn::Asked(asked);
    }

    pub(crate) fn track(&self, slots: &slots::Context, path: &[wire::ElementIdWire]) {
        let at = Drawn::At {
            slots: slots.clone(),
            path: path.to_vec(),
        };
        let was = std::mem::replace(&mut *self.0.borrow_mut(), at);
        if let Drawn::Asked(asked) = was {
            slots::widget(slots, asked.command(path.to_vec()));
        }
    }
}
