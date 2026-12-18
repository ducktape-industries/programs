//! A `.spec.json` file drawn by json-render as the screen it describes, one surface per path so
//! its state stays with its file; it sends no ops.
use json_render::{Hooks, render};
use view::design::Ladder;
use view::prelude::*;

use crate::Files;

pub(crate) fn draw(
    view: &Files,
    path: &str,
    spec: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Files>,
) -> AnyElement {
    let key = format!("files-screen-{path}");
    let surface = view.screens.get(&key);
    render(&surface, &key, spec, ladder, theme, &Hooks::default(), cx)
}
