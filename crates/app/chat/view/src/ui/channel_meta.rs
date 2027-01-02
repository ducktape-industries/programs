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
    let label = text.label();
    let (id, empty, hint, draft, save) = match text {
        Text::Description => (
            "description",
            words::NO_DESCRIPTION,
            words::DESCRIPTION_HINT,
            &details.description_draft,
            words::SET_DESCRIPTION,
        ),
        Text::Instructions => (
            "rules",
            words::NO_RULES,
            words::INSTRUCTIONS_HINT,
            &details.rules_draft,
            words::SET_RULES,
        ),
    };
    let writes = chat.may_change_room();
    let in_field = writes & !chat.are_rules_in_a_file(text);
    let said = match text {
        Text::Description => chat.room_description().map(|value| {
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
    let mut body = design::section(theme)
        .child(
            div()
                .id(SharedString::from(format!("chat-details-{id}-head")))
                .role(Role::Heading)
                .aria_level(2)
                .child(design::row_title(label, ladder, theme)),
        )
        .children((!in_field).then_some(said));
    if matches!(text, Text::Instructions) {
        body = body.child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::INSTRUCTIONS_DELIVERY),
        );
    }
    if writes {
        let set = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.save_channel_text(text, cx);
            cx.notify();
        });
        let input = Textarea::new(format!("chat-details-{id}"), draft, label)
            .placeholder(hint)
            .w_full()
            .min_h(ladder.row_tall);
        body = body.child(design::field(input, ladder, theme)).child(
            design::button(format!("chat-details-set-{id}"), save, ladder, theme, set)
                .enabled(chat.is_text_edited(text) & !details.metadata_pending),
        );
    }
    Some(body.into_any_element())
}
