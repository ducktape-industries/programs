//! The edges a person makes what is open larger or smaller by: the two away from the agent's picture, which
//! stands still, and the corner where they meet. A question to ask is one field, so it is pulled across
//! alone. Under a finger there are none: on a phone it is as wide as the screen already.
use view::design::Orientation;
use view::prelude::*;

use super::place::{Edge, Stands, in_design};
use super::{EXTENT, screen};
use crate::Quickchats;

const A_KEY_PULLS_IT: f32 = 16.;

impl Quickchats {
    pub(super) fn edges(
        &self,
        stands: &Stands,
        touch: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let is_known_how_tall = stands.is_as_tall | self.circle.stood.is_some();
        let edges: &[Edge] = match (touch, is_known_how_tall) {
            (true, _) => &[],
            (false, false) => &[Edge::Across],
            (false, true) => &[Edge::Across, Edge::Down, Edge::Corner],
        };
        let edges = edges.iter().map(|edge| handle(*edge, stands, theme, cx));
        edges.collect()
    }

    fn pull(&mut self, edge: Edge, by: (f32, f32), window: &Window, cx: &mut Context<Self>) {
        let stands = self.stands(&screen(window));
        let stood = self.circle.stood.unwrap_or_default();
        let mut pulled = self.circle.pulled.unwrap_or_else(|| stands.taken(stood));
        pulled.goes(by);
        self.circle.extent = stands.pulled(edge, &pulled, self.circle.extent);
        self.circle.pulled = Some(pulled);
        self.picking = None;
        cx.notify();
    }

    pub(super) fn let_the_edge_go(&mut self, cx: &mut Context<Self>) {
        if self.circle.pulled.take().is_some() {
            cx.store().set(EXTENT, &self.circle.extent);
        }
    }
}

fn handle(edge: Edge, stands: &Stands, theme: &Theme, cx: &mut Context<Quickchats>) -> AnyElement {
    let pulled = cx.listener(
        move |view: &mut Quickchats, by: &(Pixels, Pixels), window, cx| {
            let rem = window.rem_size();
            let by = (in_design(by.0, rem), in_design(by.1, rem));
            view.pull(edge, by, window, cx)
        },
    );
    let let_go = cx.listener(|view: &mut Quickchats, _: &(), _, cx| view.let_the_edge_go(cx));
    let stepped = cx.listener(
        move |view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
            let by = match event.keystroke.key.as_str() {
                "left" => (-A_KEY_PULLS_IT, 0.),
                "right" => (A_KEY_PULLS_IT, 0.),
                "up" => (0., -A_KEY_PULLS_IT),
                "down" => (0., A_KEY_PULLS_IT),
                _ => return,
            };
            view.pull(edge, by, window, cx);
            view.let_the_edge_go(cx);
        },
    );
    let (id, name, line) = match edge {
        Edge::Across => ("across", say!(resize_width), Orientation::Vertical),
        Edge::Down => ("down", say!(resize_height), Orientation::Horizontal),
        Edge::Corner => ("corner", say!(resize_quickchat), Orientation::Horizontal),
    };
    let id = format!("quickchat-circle-edge-{id}");
    let handle = view::resize_handle(ElementId::Name(id.into()), div().size_full())
        .size_full()
        .cursor(stands.cursor(edge))
        .on_drag(pulled)
        .on_release(let_go)
        .role(Role::Splitter)
        .aria_label(name)
        .aria_orientation(line)
        .focusable()
        .tab_stop(edge != Edge::Corner)
        .on_key_down(stepped);
    let handle = design::focus_shown(handle, theme, |style| style);
    stands.along(div(), edge).child(handle).into_any_element()
}
