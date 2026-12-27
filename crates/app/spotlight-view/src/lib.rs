//! The app's search window as it is laid out until the person picks another view for it: the rows
//! in the order `order.rs` gives them, their headings, and what is said while none is found.
mod order;

use serde::{Deserialize, Serialize};
use view::design::{self, announced, space};
use view::methods::{SpotlightFound, SpotlightSource};
use view::prelude::*;
use view::{FontWeight, particle};

use crate::order::Heading;

const SEARCHING: Words = Words::new(
    "Searching messages and pages",
    "메시지와 페이지에서 찾는 중",
);
const MISSED: Words = Words::new(
    "Some messages or pages could not be searched.",
    "검색하지 못한 메시지나 페이지가 있습니다.",
);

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
    const SPEAKS: &'static [Tongue] = &[Tongue::Korean];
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
        let ladder = window.ladder();
        let theme = *cx.global::<Theme>();
        let Some(found) = &self.found else {
            return div();
        };
        let groups = order::groups(found);
        if groups.is_empty() {
            let nothing_for = self.nothing_for.as_deref();
            return none_found(&found.sources, nothing_for, &ladder, &theme);
        }
        let groups = groups.into_iter().enumerate().map(|(nth, group)| {
            let heading = heading(group.heading).map(|heading| {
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

fn heading(heading: Heading) -> Option<String> {
    match heading {
        Heading::None => None,
        Heading::Found(title) => Some(title),
        Heading::Recent => Some(says!("Recent", "최근").to_owned()),
        Heading::All => Some(says!("All", "전체").to_owned()),
    }
}

fn none_found(
    sources: &[SpotlightSource],
    nothing_for: Option<&str>,
    ladder: &design::Ladder,
    theme: &Theme,
) -> view::Div {
    let nothing = nothing_for.filter(|_| !sources.iter().any(|source| source.searching));
    let searching = nothing.is_none();
    let missed = !searching & sources.iter().any(|source| source.missed);
    let said = nothing.map_or_else(
        || SEARCHING.to_owned(),
        |text| {
            says!(
                format!("Nothing matches “{text}”"),
                format!(
                    "{} 맞는 항목이 없습니다",
                    particle::with(&format!("“{text}”"))
                )
            )
        },
    );
    let line = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(announced(div().id("none")).child(said))
        .when(searching, |line| {
            line.child(design::spinner("searching", SEARCHING, theme))
        });
    let missed = missed.then(|| announced(div().id("missed")).child(MISSED));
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
