//! The app's search window as it is laid out until the person picks another view for it: the rows
//! in the order `order.rs` gives them, their headings, and what is said while none is found.
mod order;
mod words;

use serde::{Deserialize, Serialize};
use view::FontWeight;
use view::design::{self, announced, space};
use view::methods::{SpotlightFound, SpotlightSource};
use view::prelude::*;

use crate::words::Tongue;

#[derive(Default, Serialize, Deserialize)]
pub struct Spotlight {
    #[serde(skip)]
    found: Option<SpotlightFound>,
    /// The last text every network answered with nothing, until a row shows again.
    #[serde(skip)]
    nothing_for: Option<String>,
}

impl View for Spotlight {
    const NAME: &'static str = "Spotlight";
    const DESCRIPTION: &'static str = "How Spotlight orders what it finds: what you ran last first, then the best match, an app of the network in front before the rest.";
    const ICON: &'static str = "icons/search.svg";
    const CAPABILITIES: &'static [Capability] = &[Capability::Spotlight];
    const DOORLESS: bool = true;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<WatchSpotlightFound>((), |view, found, cx| match found {
            Ok(found) => {
                view.hear(found);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("what was found", &refusal),
        })
        .detach();
    }
}

impl Spotlight {
    fn hear(&mut self, found: SpotlightFound) {
        let is_out = |source: &SpotlightSource| source.searching | source.earlier;
        let mut sections = found.sources.iter().flat_map(|source| &source.sections);
        if sections.any(|section| !section.rows.is_empty()) {
            self.nothing_for = None;
        } else if !found.sources.iter().any(is_out) {
            self.nothing_for = Some(found.text.clone());
        }
        self.found = Some(found);
    }
}

impl Render for Spotlight {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (tongue, ladder) = (Tongue::of(window), window.ladder());
        let theme = *cx.global::<Theme>();
        let Some(found) = &self.found else {
            return div();
        };
        let groups = order::groups(found);
        if groups.is_empty() {
            let nothing_for = self.nothing_for.as_deref();
            return none_found(&found.sources, nothing_for, tongue, &ladder, &theme);
        }
        let groups = groups.into_iter().enumerate().map(|(nth, group)| {
            let heading = tongue.heading(&group.heading).map(|heading| {
                div()
                    .id(("heading", nth))
                    .text_type(ladder.caption)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.muted)
                    .px(space::BLOCK)
                    .pt(space::SM)
                    .pb(space::XXS)
                    .child(heading)
            });
            div()
                .flex()
                .flex_col()
                .children(heading)
                .children(group.rows.into_iter().map(spotlight_row))
        });
        div().flex().flex_col().children(groups)
    }
}

fn none_found(
    sources: &[SpotlightSource],
    nothing_for: Option<&str>,
    tongue: Tongue,
    ladder: &design::Ladder,
    theme: &Theme,
) -> view::Div {
    let nothing = nothing_for.filter(|_| !sources.iter().any(|source| source.searching));
    let searching = nothing.is_none();
    let missed = !searching & sources.iter().any(|source| source.missed);
    let said = nothing.map_or_else(
        || tongue.searching().to_owned(),
        |text| tongue.nothing(text),
    );
    let line = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(announced(div().id("none")).child(said))
        .when(searching, |line| {
            line.child(design::spinner("searching", tongue.searching(), theme))
        });
    let missed = missed.then(|| announced(div().id("missed")).child(tongue.missed()));
    div()
        .px(space::BLOCK)
        .py(space::LG)
        .flex()
        .flex_col()
        .gap(space::XXS)
        .text_type(ladder.body)
        .text_color(theme.muted)
        .child(line)
        .children(missed)
}

export_view!(Spotlight);

#[cfg(test)]
mod tests;
