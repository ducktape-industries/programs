//! A widget in its place: the line under the room's title, the pinned card over the messages and
//! the side pane on the desktop; the same line and card in the phone's room, the side widget as a
//! section of its details. Reads the widgets the open room names; writes the fold and the pane.
mod sections;

use serde_json::Value;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use crate::ui::side::Beside;
use crate::widget::{Ages, Kind, Scope, Shape, Shown, Slot, Text, fill, holds};
use crate::{Chat, words};

fn ages(shape: &Shape, reply: &Value, rows: &[&Value], app: &App) -> Ages {
    let times = shape.times(reply, rows);
    let told = app.timed(move |now| -> Ages {
        let told = |then: &u64| (*then, design::ago(now, *then));
        times.iter().map(told).collect()
    });
    told.unwrap_or_default()
}

fn scope<'a>(chat: &'a Chat, count: Option<usize>, ages: &'a Ages) -> Scope<'a> {
    Scope {
        me: chat.my_account(),
        names: Some(chat.names()),
        count,
        ages,
        room: chat.room.as_ref().map(|room| room.id.as_str()),
    }
}

pub(super) const SIDE_BUTTON: &str = "chat-room-widget";

fn key(slot: Slot, part: impl std::fmt::Display) -> String {
    format!("chat-widget-{}-{part}", slot.name())
}

pub(crate) fn line(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shown = chat.widget(Slot::Header)?;
    let (theme, ladder) = (*theme, *ladder);
    Some(match shown {
        Shown::Loading => {
            design::spinner_after(drawn_line(chat, cx, &theme, &ladder), &theme).into_any_element()
        }
        Shown::Failed { .. } | Shown::Ready { .. } => {
            let drawn = move |chat: &mut Chat, _: &mut Window, cx: &mut Context<Chat>| {
                drawn_line(chat, cx, &theme, &ladder)
            };
            cx.part(key(Slot::Header, "line"), drawn).into_any_element()
        }
    })
}

fn drawn_line(chat: &Chat, app: &App, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let said = chat.widget(Slot::Header).map(|shown| {
        let said = match shown {
            Shown::Loading => words::WIDGET_LOADING.to_owned(),
            Shown::Failed { why, .. } => why.clone(),
            Shown::Ready {
                widget,
                reply,
                rows,
                text,
            } => match (&widget.view.kind, text) {
                (Kind::Text, Some(text)) => first_line(text),
                _ => summary(chat, &widget.view, reply, rows, app),
            },
        };
        format!("{}: {said}", shown.title())
    });
    div()
        .id(key(Slot::Header, "line"))
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .map(|words| design::one_line(words, ladder))
        .children(said)
}

// A text widget's header line: the words of the file's first paragraph or
// quote, its markup left out, or why it has none.
fn first_line(text: &Text) -> String {
    let markdown = match &text.text {
        Ok(markdown) => markdown,
        Err(why) => return why.clone(),
    };
    let blocks = conversations_contract::parse_message(markdown);
    let said = blocks.iter().find_map(|block| match block {
        conversations_contract::Block::Paragraph(spans)
        | conversations_contract::Block::Quote(spans) => Some(
            spans
                .iter()
                .map(|span| span.text.as_str())
                .collect::<String>(),
        ),
        _ => None,
    });
    said.unwrap_or_else(|| words::WIDGET_EMPTY.to_owned())
}

fn summary(chat: &Chat, shape: &Shape, reply: &Value, rows: &[Value], app: &App) -> String {
    let rows = shape.rows(rows);
    let ages = ages(shape, reply, &rows, app);
    let said = match shape.kind {
        Kind::Stat => figure(shape, reply, &scope(chat, Some(rows.len()), &ages)),
        Kind::Columns => shape
            .columns(&rows)
            .iter()
            .map(|(value, items)| format!("{value} {}", items.len()))
            .collect::<Vec<_>>()
            .join(" · "),
        Kind::Table => words::widget_rows(rows.len()),
        Kind::List if shape.group_by.is_some() => shape
            .sections(&rows)
            .iter()
            .map(|(value, items)| match shape.icons.get(value) {
                Some(icon) => format!("{icon} {value} {}", items.len()),
                None => format!("{value} {}", items.len()),
            })
            .collect::<Vec<_>>()
            .join(" · "),
        Kind::Text => String::new(),
        Kind::List | Kind::Checklist => {
            let item = shape.item.as_deref().unwrap_or_default();
            let scope = scope(chat, None, &ages);
            let items: Vec<String> = rows.iter().map(|row| fill(item, row, &scope)).collect();
            items.join(" · ")
        }
    };
    match said.trim().is_empty() {
        true => shape.nothing(),
        false => said,
    }
}

fn figure(shape: &Shape, reply: &Value, scope: &Scope) -> String {
    let value = fill(shape.value.as_deref().unwrap_or_default(), reply, scope);
    match &shape.label {
        Some(label) => format!("{value} {}", fill(label, reply, scope)),
        None => value,
    }
}

pub(crate) fn pinned(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shown = chat.widget(Slot::Pinned)?;
    let room = &chat.room.as_ref()?.id;
    let open = !chat.widgets.folded.contains(room);
    let fold = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.fold_widget();
        cx.notify();
    });
    let head = div()
        .id(key(Slot::Pinned, "fold"))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .role(Role::Button)
        .focusable()
        .aria_expanded(open)
        .on_click(fold)
        .py(design::space::XXS)
        .my(Rems(0.) - design::space::XXS)
        .map(|head| design::pressed_row(head, ladder))
        .child(design::fold_mark(open, ladder.icon_row))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(shown.title().to_owned()),
        );
    let body = open.then(|| {
        let body = div()
            .id(key(Slot::Pinned, "body"))
            .overflow_y_scroll()
            .child(body(Slot::Pinned, cx, theme, ladder));
        fitted(body, |size, style| style.max_h(size.height * 0.4))
    });
    Some(
        div()
            .id(key(Slot::Pinned, "card"))
            .mx(design::space::MD)
            .my(design::space::SM)
            .p(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_type(ladder.body)
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(head)
            .children(body)
            .into_any_element(),
    )
}

pub(crate) fn side_button(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    chat.widget_path(Slot::Side)?;
    let title = side_title(chat);
    let toggle = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.toggle_widget_side(cx);
        if chat.widget_side_shown() {
            window.focus(key(Slot::Side, "close"));
        }
        cx.notify();
    });
    let title = title.to_owned();
    Some(match chat.lists_topics(cx) {
        true => {
            let look = (theme, ladder);
            super::room::icon(SIDE_BUTTON, "layout-dashboard", title, look, toggle)
                .into_any_element()
        }
        false => design::button(SIDE_BUTTON, title, ladder, theme, toggle).into_any_element(),
    })
}

pub(crate) fn side_title(chat: &Chat) -> &str {
    chat.widget(Slot::Side)
        .map_or(words::WIDGET.said(), Shown::title)
}

pub(crate) fn side(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let close =
        cx.listener(|chat, _: &ClickEvent, window, cx| chat.shut(Beside::Widget, window, cx));
    let title = side_title(chat);
    div()
        .id(key(Slot::Side, "pane"))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(
            design::section(theme).child(design::section_bar(
                div()
                    .id(key(Slot::Side, "title"))
                    .text_type(ladder.body)
                    .font_weight(FontWeight::MEDIUM)
                    .role(Role::Heading)
                    .aria_level(2)
                    .child(title.to_owned()),
                design::button(
                    key(Slot::Side, "close"),
                    words::close_widget(title),
                    ladder,
                    theme,
                    close,
                ),
            )),
        )
        .child(
            div()
                .id(key(Slot::Side, "scroll"))
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(design::space::BLOCK)
                .py(design::space::MD)
                .child(body(Slot::Side, cx, theme, ladder)),
        )
}

pub(crate) fn section(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shown = chat.widget(Slot::Side)?;
    Some(
        div()
            .id(key(Slot::Side, "section"))
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .p(design::space::BLOCK)
            .child(
                div()
                    .id(key(Slot::Side, "title"))
                    .text_type(ladder.heading)
                    .font_weight(FontWeight::MEDIUM)
                    .role(Role::Heading)
                    .aria_level(2)
                    .child(shown.title().to_owned()),
            )
            .child(body(Slot::Side, cx, theme, ladder))
            .into_any_element(),
    )
}

fn body(slot: Slot, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    let id = key(slot, "drawn");
    cx.part(id.clone(), move |chat, _, cx| {
        div()
            .id(id.clone())
            .child(drawn(chat, slot, cx, &theme, &ladder))
    })
}

fn drawn(
    chat: &Chat,
    slot: Slot,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let quiet = |part: &str, said: String, color: Hsla| {
        div()
            .id(key(slot, part))
            .text_type(ladder.secondary)
            .text_color(color)
            .child(said)
            .into_any_element()
    };
    let Some(shown) = chat.widget(slot) else {
        return div().into_any_element();
    };
    let (widget, reply, rows, text) = match shown {
        Shown::Loading => {
            let line = div()
                .id(key(slot, "loading"))
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::WIDGET_LOADING);
            return design::spinner_after(line, theme).into_any_element();
        }
        Shown::Failed { why, .. } => return quiet("failed", why.clone(), theme.danger),
        Shown::Ready {
            widget,
            reply,
            rows,
            text,
        } => (widget, reply, rows, text),
    };
    if widget.view.kind == Kind::Text {
        return match text.as_ref().map(|text| (&text.path, &text.text)) {
            Some((path, Ok(said))) => markdown_view(chat, slot, (path, said), cx, theme, ladder),
            Some((_, Err(why))) => quiet("empty", why.clone(), theme.muted),
            None => quiet("empty", widget.view.nothing(), theme.muted),
        };
    }
    let shape = &widget.view;
    let rows = shape.rows(rows);
    if rows.is_empty() && !matches!(shape.kind, Kind::Stat | Kind::Columns) {
        return quiet("empty", shape.nothing(), theme.muted);
    }
    let draw = Draw {
        chat,
        slot,
        path: chat.widget_path(slot).unwrap_or_default(),
        shape,
        ages: &ages(shape, reply, &rows, cx),
        theme,
        ladder,
    };
    match shape.kind {
        Kind::List if shape.in_parts() => draw.parted(&rows, cx),
        Kind::List => draw.list(&rows, cx),
        Kind::Checklist => draw.checklist(&rows, cx),
        Kind::Columns => draw.columns(&rows, cx),
        Kind::Table => draw.table(&widget.title, &rows, cx),
        Kind::Stat => draw.stat(reply, rows.len()),
        Kind::Text => div().into_any_element(),
    }
}

// A file's markdown as chat reads a message's, drawn as the markdown crate draws a document.
fn markdown_view(
    chat: &Chat,
    slot: Slot,
    (path, said): (&str, &str),
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let names = chat.names();
    let parsed = conversations_contract::parse_message(said);
    let mentions = conversations_contract::document::Mentions::NameOnly;
    let document = conversations_contract::document::read(&parsed, names, mentions);
    let on_link = markdown::OnLink::new(cx.listener(|chat, link: &String, _, cx| {
        chat.open_link(link.clone(), cx);
    }));
    let name = key(slot, "text");
    let widget = format!("chat-widget-{path}");
    let mut fence = (chat.fences).in_document(widget, &name, ladder, theme, cx);
    let drawn = match ladder.touch {
        true => markdown::phone::markdown(&name, &document, &on_link, &mut fence, ladder, theme),
        false => markdown::desktop::render_blocks(&name, &document, theme, &on_link, &mut fence),
    };
    div()
        .id(name.clone())
        .text_type(ladder.body)
        .child(drawn)
        .into_any_element()
}

struct Draw<'a> {
    chat: &'a Chat,
    slot: Slot,
    // the file the widget is read from: what the reader's folds are kept by
    path: &'a str,
    shape: &'a Shape,
    ages: &'a Ages,
    theme: &'a Theme,
    ladder: &'a Ladder,
}

impl Draw<'_> {
    fn scope(&self, count: Option<usize>) -> Scope<'_> {
        scope(self.chat, count, self.ages)
    }

    fn item(&self, row: &Value) -> String {
        let item = self.shape.item.as_deref().unwrap_or_default();
        fill(item, row, &self.scope(None))
    }

    fn entry(
        &self,
        part: String,
        said: impl IntoElement,
        label: Option<String>,
        row: &Value,
        cx: &mut Context<Chat>,
    ) -> AnyElement {
        let theme = self.theme;
        let entry = div()
            .id(key(self.slot, part))
            .px(design::space::XXS)
            .py(design::space::XXS)
            .child(said);
        let Some(target) = self.shape.target(row, &self.scope(None)) else {
            return entry.into_any_element();
        };
        let address = self.chat.widget_address(&target);
        let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.open_widget_target(target.clone(), cx);
        });
        let entry = entry
            .when(self.ladder.touch, |entry| {
                entry.min_h(self.ladder.hit).flex().items_center()
            })
            .when_some(address, |entry, address| entry.resource(address))
            .role(Role::Link)
            .focusable()
            .hover(|style| style.bg(theme.surface_raised))
            .on_click(open);
        match label {
            Some(label) => entry.aria_label(label).into_any_element(),
            None => entry.into_any_element(),
        }
    }

    fn list(&self, rows: &[&Value], cx: &mut Context<Chat>) -> AnyElement {
        let entries: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(at, row)| self.entry(at.to_string(), self.item(row), None, row, cx))
            .collect();
        div().flex().flex_col().children(entries).into_any_element()
    }

    fn checklist(&self, rows: &[&Value], cx: &mut Context<Chat>) -> AnyElement {
        let entries: Vec<AnyElement> = rows
            .iter()
            .enumerate()
            .map(|(at, row)| {
                let done = self.shape.checked.as_ref().is_some_and(|f| holds(f, row));
                let item = self.item(row);
                let label = words::checked(&item, done);
                let said = div()
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .child(design::tick(done, self.theme))
                    .child(div().min_w_0().child(item));
                self.entry(at.to_string(), said, Some(label), row, cx)
            })
            .collect();
        div().flex().flex_col().children(entries).into_any_element()
    }

    fn columns(&self, rows: &[&Value], cx: &mut Context<Chat>) -> AnyElement {
        let theme = self.theme;
        let mut columns = Vec::new();
        for (index, (value, items)) in self.shape.columns(rows).into_iter().enumerate() {
            let entries: Vec<AnyElement> = items
                .iter()
                .enumerate()
                .map(|(at, row)| self.entry(format!("{index}-{at}"), self.item(row), None, row, cx))
                .collect();
            let head = div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{value} · {}", items.len()));
            columns.push(
                div()
                    .id(key(self.slot, format!("column-{index}")))
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .w(px(COLUMN_W))
                    .gap(design::space::XXS)
                    .p(design::space::SM)
                    .bg(theme.surface_raised)
                    .child(head)
                    .children(entries),
            );
        }
        div()
            .id(key(self.slot, "columns"))
            .flex()
            .gap(design::space::SM)
            .overflow_x_scroll()
            .children(columns)
            .into_any_element()
    }

    fn table(&self, title: &str, rows: &[&Value], cx: &mut Context<Chat>) -> AnyElement {
        let scope = self.scope(None);
        let columns = &self.shape.columns;
        let cell = |id: String, role: Role, child: AnyElement| {
            div()
                .id(id)
                .flex_1()
                .min_w(px(0.))
                .px(design::space::XXS)
                .role(role)
                .child(child)
        };
        let header = columns.iter().enumerate().map(|(index, column)| {
            let title = div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(column.title.clone());
            cell(
                key(self.slot, format!("head-{index}")),
                Role::ColumnHeader,
                title.into_any_element(),
            )
        });
        let header = div()
            .id(key(self.slot, "head"))
            .flex()
            .role(Role::Row)
            .children(header);
        let mut body = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let mut cells = Vec::new();
            for (index, column) in columns.iter().enumerate() {
                let said = fill(&column.value, row, &scope);
                let child = match index {
                    0 => self.entry(format!("{at}-link"), said, None, row, cx),
                    _ => div().child(said).into_any_element(),
                };
                cells.push(cell(
                    key(self.slot, format!("{at}-{index}")),
                    Role::Cell,
                    child,
                ));
            }
            body.push(
                div()
                    .id(key(self.slot, format!("row-{at}")))
                    .flex()
                    .role(Role::Row)
                    .children(cells),
            );
        }
        div()
            .id(key(self.slot, "table"))
            .flex()
            .flex_col()
            .role(Role::Table)
            .aria_label(title.to_owned())
            .child(header)
            .children(body)
            .into_any_element()
    }

    fn stat(&self, reply: &Value, count: usize) -> AnyElement {
        let scope = self.scope(Some(count));
        let value = fill(
            self.shape.value.as_deref().unwrap_or_default(),
            reply,
            &scope,
        );
        let label = self.shape.label.as_ref().map(|label| {
            div()
                .text_type(self.ladder.secondary)
                .text_color(self.theme.muted)
                .child(fill(label, reply, &scope))
        });
        div()
            .id(key(self.slot, "stat"))
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(design::text::TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(value),
            )
            .children(label)
            .into_any_element()
    }
}

const COLUMN_W: f32 = 200.;
