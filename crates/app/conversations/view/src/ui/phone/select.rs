//! The words of a message in a sheet of their own, in a field that is only read, where a finger chooses
//! some of them with the phone's own handles: Copy and Quote take what is chosen. It opens with all of
//! them chosen, so the handles are there to be dragged, and keeps the words it opened with.
use view::design::{self, Ladder, space};
use view::prelude::*;

use crate::message::ChatMessage;
use crate::state::{Mode, Pane};
use crate::{Conversation, words};

pub(super) const WORDS: &str = "chat-select-words";
const MOST_OF_THE_WINDOW: f32 = 0.5;

impl Conversation {
    pub(super) fn is_selectable(&self, message: &ChatMessage) -> bool {
        self.host_selects_where_only_read && !message.deleted && self.has_words(message)
    }

    pub(crate) fn words_to_select(&self, pane: Pane, seq: u64) -> Option<TextField> {
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        let words = (self.is_selectable(message)).then(|| self.text_of(message))?;
        let all = 0..words.len();
        let mut field = TextField::new(words);
        field.select(all);
        Some(field)
    }

    pub(crate) fn settle_selecting(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &self.menu else { return };
        if menu.mode != Mode::Selecting {
            return;
        }
        let messages = self.fold(menu.pane);
        let mut messages = messages.iter();
        let stands = messages.any(|message| message.seq == menu.seq && !message.deleted);
        if !stands {
            self.close_menu();
            cx.notify();
        }
    }
}

pub(super) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = (chat.menu.as_ref()).filter(|menu| menu.mode == Mode::Selecting)?;
    let field = menu.words.as_ref()?;
    let of = (menu.pane, menu.seq);
    let has_chosen = !field.selected().trim().is_empty();
    let (_, tall) = chat.layout.window;
    let text = Textarea::new(WORDS, field, words::SELECT_TEXT)
        .read_only(true)
        .caret_only()
        .w_full()
        .max_h(px(tall * MOST_OF_THE_WINDOW))
        .text_type(ladder.body);
    let copy = cx.listener({
        let field = field.clone();
        move |chat, _: &ClickEvent, _window, cx| {
            chat.close_menu();
            chat.copy_text(field.selected(), &words::MESSAGE_TEXT, cx);
        }
    });
    let copy = design::button("chat-select-copy", words::COPY, ladder, theme, copy)
        .icon("copy")
        .enabled(has_chosen);
    let quote = chat.may_quote(menu.pane, menu.seq).then(|| {
        let field = field.clone();
        let quote = cx.listener(move |chat, _: &ClickEvent, window, cx| {
            chat.quote_words(of, (field.selected(), &field.text()), window, cx);
        });
        design::button("chat-select-quote", words::QUOTE, ladder, theme, quote)
            .icon("quote")
            .enabled(has_chosen)
    });
    let share = |button: AnyElement| div().flex_1().flex().flex_col().child(button);
    let acts = [
        Some(copy.into_any_element()),
        quote.map(IntoElement::into_any_element),
    ];
    let foot = div()
        .flex()
        .gap(space::SM)
        .px(space::BLOCK)
        .py(space::MD)
        .border_t_1()
        .border_color(theme.border)
        .children(acts.into_iter().flatten().map(share));
    let body = div()
        .id("chat-select")
        .flex()
        .flex_col()
        .child(design::sheet_title(
            "chat-select-head",
            words::SELECT_TEXT,
            ladder,
            theme,
        ))
        .child(div().px(space::BLOCK).py(space::LG).child(text))
        .child(foot);
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    Some(
        design::sheet("chat-select-sheet", words::SELECT_TEXT, ladder, theme)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}
