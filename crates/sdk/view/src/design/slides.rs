//! The mark under what is picked, which slides there from what was picked before: the edge that
//! leads arrives first and the one behind it follows, so the mark stretches on its way. It is two
//! marks laid over one another, one quick and one slow.
use super::{LEADS, TRAILS};
use crate::motion::{Motion, Moves};
use crate::prelude::*;
use crate::{Div, Stateful};

pub fn slid_marks(of: &str, placed: impl Fn(Stateful<Div>) -> Stateful<Div>) -> [Stateful<Div>; 2] {
    [("trails", TRAILS), ("leads", LEADS)].map(|(edge, timing)| {
        let slides = Motion {
            moves: Some(Moves {
                timing,
                name: Some(format!("{of}/{edge}")),
                ..Default::default()
            }),
            ..Default::default()
        };
        placed(div().id(edge).absolute()).motion(slides)
    })
}

pub(super) fn strip_of(tab: &ElementId) -> String {
    let id = tab.to_string();
    let key = id.rfind(['-', '/']).unwrap_or(id.len());
    id[..key].to_owned()
}
