//! The providers a setup form picks from: each one model holds accounts for, with how many it
//! holds and how many are ready now; `set` takes the provider a press picked. The accounts
//! themselves are shown and changed in model's own view, Models.
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use super::{pick, waiting};
use crate::Agents;
use crate::words::serving_words;

pub(crate) fn providers(
    view: &Agents,
    picked: Option<&str>,
    id: &'static str,
    set: impl Fn(&mut Agents, String, &mut Context<Agents>) + Clone + 'static,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(shown) = waiting(id, &view.providers, cx, theme, ladder) {
        return shown;
    }
    let providers = view.providers.ready().map_or(&[][..], Vec::as_slice);
    let rows: Vec<_> = view::keyed(providers, |held| format!("{id}-{}", held.provider))
        .map(|(row_id, held)| {
            let provider = held.provider.clone();
            let (now, tone) = serving_words(held.serving, theme);
            let chose = provider.clone();
            let set = set.clone();
            let choose = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                set(view, chose.clone(), cx);
                cx.notify();
            });
            pick(row_id, picked == Some(provider.as_str()), theme, ladder)
                .on_click(choose)
                .child(
                    design::mono(provider)
                        .text_type(ladder.small)
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_type(ladder.caption)
                        .text_color(theme.muted)
                        .child(design::plural(held.accounts as u64, "account", "accounts")),
                )
                .child(
                    div()
                        .flex_none()
                        .text_type(ladder.caption)
                        .text_color(tone)
                        .child(now),
                )
        })
        .collect();
    let unheld = picked
        .filter(|provider| !providers.iter().any(|held| held.provider == *provider))
        .map(|provider| {
            div()
                .id(SharedString::from(format!("{id}-unheld")))
                .text_type(ladder.caption)
                .text_color(theme.danger)
                .child(format!(
                    "The file names provider {provider}, which no node holds an account for: pick one above."
                ))
        });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .children(rows)
        .children(unheld)
        .when(providers.is_empty(), |list| {
            list.child(design::quiet(
                "No node holds a model account yet: add one in Models.",
                theme,
            ))
        })
        .into_any_element()
}
