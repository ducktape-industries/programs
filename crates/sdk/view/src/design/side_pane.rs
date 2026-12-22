//! A pane docked beside the rest of a view: the width it wants, the least it takes and what it
//! keeps for its neighbour, the line between them included. The host's flex fits it, so a view
//! decides only whether it docks.
use super::Held;
use crate::prelude::*;
use crate::relative;
use crate::wire::HoldSide;
use gpui::{DefiniteLength, Size};

const LINE: f32 = 1.;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wants {
    Width(f32),
    Share(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidePane {
    side: HoldSide,
    wants: Wants,
    least: f32,
    most: Option<f32>,
    keeps: f32,
}

impl SidePane {
    pub fn before(least: f32, keeps: f32) -> Self {
        Self {
            side: HoldSide::Before,
            wants: Wants::Width(least),
            least,
            most: None,
            keeps,
        }
    }

    pub fn after(least: f32, keeps: f32) -> Self {
        Self {
            side: HoldSide::After,
            ..Self::before(least, keeps)
        }
    }

    pub fn at_most(mut self, most: f32) -> Self {
        self.most = Some(most);
        self
    }

    pub fn wants(mut self, width: f32) -> Self {
        self.wants = Wants::Width(width);
        self
    }

    pub fn wants_share(mut self, share: f32) -> Self {
        self.wants = Wants::Share(share);
        self
    }

    pub fn docks(&self, width: Pixels) -> bool {
        f32::from(width) >= self.least + self.keeps
    }

    fn widest(&self, width: Pixels) -> f32 {
        (f32::from(width) - self.keeps)
            .min(self.most.unwrap_or(f32::INFINITY))
            .max(self.least)
    }

    pub fn width(&self, width: Pixels) -> f32 {
        let wanted = match self.wants {
            Wants::Width(wanted) => wanted,
            Wants::Share(share) => f32::from(width) * share,
        };
        wanted.clamp(self.least, self.widest(width))
    }

    pub fn held(&self, size: Size<Pixels>) -> Held {
        Held {
            side: self.side,
            size: self.width(size.width),
            min: self.least,
            max: self.widest(size.width),
        }
    }

    pub fn pane<E: Styled>(&self, pane: E) -> E {
        let wanted: DefiniteLength = match self.wants {
            Wants::Width(wanted) => px(wanted).into(),
            Wants::Share(share) => relative(share),
        };
        let pane = pane.flex_initial().min_w(px(self.least)).w(wanted);
        match self.most {
            Some(most) => pane.max_w(px(most)),
            None => pane,
        }
    }

    pub fn rest<E: Styled>(&self, rest: E) -> E {
        rest.flex_1().min_w(px(self.keeps - LINE))
    }
}
