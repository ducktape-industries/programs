//! Channel descriptions and canonical agent instructions in both details surfaces.
use crate::{Chat, words};
use view::design::Ladder;
use view::prelude::*;

use crate::channel_meta::Text;

pub(crate) fn sections(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    [Text::Description, Text::Instructions]
        .into_iter()
        .filter_map(|text| section(chat, text, cx, theme, ladder))
        .collect()
}

fn section(
    chat: &Chat,
    text: Text,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let details = chat.details.as_ref()?;
    let (id, label, empty, hint, draft, value, save, clear) = match text {
        Text::Description => (
            "description",
            words::DESCRIPTION,
            words::NO_DESCRIPTION,
            words::DESCRIPTION_HINT,
            &details.description_draft,
            chat.room_description(),
            "Save description",
            "Clear description",
        ),
        Text::Instructions => (
            "rules",
            words::RULES,
            words::NO_RULES,
            words::INSTRUCTIONS_HINT,
            &details.rules_draft,
            chat.room_rules(),
            words::SET_RULES,
            words::CLEAR_RULES,
        ),
    };
    let said = match text {
        Text::Description => value.map(|value| {
            div()
                .text_type(ladder.body)
                .child(value.to_owned())
                .into_any_element()
        }),
        Text::Instructions => crate::ui::rules::said(chat, theme, ladder),
    };
    let said = said.unwrap_or_else(|| {
        div()
            .text_type(ladder.body)
            .text_color(theme.muted)
            .child(empty)
            .into_any_element()
    });
    let mut body = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .child(said);
    if matches!(text, Text::Instructions) {
        body = body.child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::INSTRUCTIONS_DELIVERY),
        );
    }
    if chat.may_change_room() {
        let set = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.save_channel_text(text, false, cx);
            cx.notify();
        });
        let remove = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.save_channel_text(text, true, cx);
            cx.notify();
        });
        let drafted = draft.text();
        let unchanged = drafted.trim().is_empty() || value == Some(drafted.trim());
        let input = Textarea::new(format!("chat-details-{id}"), draft, label)
            .placeholder(hint)
            .w_full()
            .min_h(ladder.row_tall);
        body = body
            .child(design::field(input, ladder, theme).label(label))
            .child(
                design::button(format!("chat-details-set-{id}"), save, ladder, theme, set)
                    .enabled(!unchanged && !details.metadata_pending),
            );
        if value.is_some() {
            body = body.child(
                design::button(
                    format!("chat-details-clear-{id}"),
                    clear,
                    ladder,
                    theme,
                    remove,
                )
                .enabled(!details.metadata_pending),
            );
        }
    }
    Some(
        div()
            .flex()
            .flex_col()
            .child(design::section_head(
                format!("chat-details-{id}-head"),
                label,
                ladder,
                theme,
            ))
            .child(body)
            .into_any_element(),
    )
}
