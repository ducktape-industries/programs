//! The emoji picker: the section rail, the search with its skin tone, and one list of every
//! section that lowers only the lines it shows, or a search's matches, or Add :name: when none
//! match. The desktop's popup is drawn here; the phone's sheet draws the same parts.
use std::rc::Rc;

use view::FontWeight;
use view::design::{Ladder, Orientation, Said};
use view::prelude::*;
use view::{Div, ScrollStrategy, WeakEntity};

use super::focus_key;
use crate::emoji::{self, Block, Line, Sheet};
use crate::state::Jump;
use crate::words;
use crate::{Conversation, Menu, Mode};

const CELL: f32 = design::height::CONTROL as f32;
const COLUMNS: usize = 10;
const LINES: f32 = 15.;
const INSET: f32 = design::spacing::SM as f32;
const TIGHT: f32 = design::spacing::XXS as f32;
const HAIR: f32 = design::spacing::HAIR as f32;
const APART: f32 = design::spacing::MD as f32;
const RAIL: f32 = CELL + 2. * TIGHT;
const BAR_GUTTER: f32 = 16.;

/// How a picker is laid out: the desktop popup's cells or the phone sheet's.
#[derive(Clone, Copy)]
pub(crate) struct Fit {
    pub(crate) columns: usize,
    pub(crate) cell: Pixels,
    pub(crate) gap: Pixels,
    pub(crate) inset: Pixels,
    pub(crate) glyph: design::Type,
    pub(crate) touch: bool,
}

const BESIDE_THE_CELLS: f32 = RAIL + 1. + 2. * INSET + BAR_GUTTER;

fn desk(cx: &App) -> Fit {
    let columns = cx.measure(|screen| {
        let around = 2. * super::MARGIN + BESIDE_THE_CELLS;
        let fits = (f32::from(screen.width) - around) / CELL;
        (fits.max(1.) as usize).min(COLUMNS)
    });
    Fit {
        columns,
        cell: px(CELL),
        gap: px(0.),
        inset: px(INSET),
        glyph: design::Type::size(design::text::TITLE),
        touch: false,
    }
}

pub(super) fn picker_size() -> (f32, f32) {
    (BESIDE_THE_CELLS + COLUMNS as f32 * CELL, LINES * CELL)
}

pub(super) fn reactions(
    chat: &Conversation,
    menu: &Menu,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let fit = desk(cx);
    let sheet = Rc::new(sheet(chat, fit.columns));
    let key = focus_key(menu.pane, Mode::Reactions);
    let pane = div()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .child(top(chat, menu.seq, key, fit, cx, theme, ladder))
        .children(tones(chat, fit, cx, theme))
        .child(list(chat, menu.seq, &sheet, fit, cx, theme, ladder))
        .children(shown(chat, &sheet, theme, ladder));
    div()
        .id("chat-reaction-picker")
        .size_full()
        .flex()
        .child(rail(chat, &sheet, fit, cx, theme, ladder))
        .child(pane)
        .into_any_element()
}

pub(crate) fn sheet(chat: &Conversation, columns: usize) -> Sheet {
    let query = chat.picker.query.text();
    let blocks = match query.trim().is_empty() {
        true => browsing(chat),
        false => found(chat, &query),
    };
    Sheet::new(blocks, columns)
}

fn browsing(chat: &Conversation) -> Vec<Block> {
    let tone = chat.skin_tone;
    let (custom, note) = match chat.reactable().map(|custom| custom.shown()) {
        None => (Vec::new(), Some(words::SEALED_CUSTOM_EMOJI)),
        Some(shown) if shown.is_empty() => (Vec::new(), Some(words::NO_CUSTOM_EMOJI)),
        Some(shown) => (shown, None),
    };
    let mut blocks = vec![
        Block {
            key: "recent",
            label: words::RECENT_EMOJI.into(),
            emoji: chat.frequent_reactions(),
            note: None,
        },
        Block {
            key: "custom",
            label: words::CUSTOM_EMOJI.into(),
            emoji: custom,
            note,
        },
    ];
    blocks.extend(emoji::SECTIONS.iter().map(|section| {
        Block {
            key: section.name,
            label: section.name.into(),
            emoji: section
                .emoji
                .iter()
                .map(|&one| emoji::toned(one, tone).to_owned())
                .collect(),
            note: None,
        }
    }));
    blocks
}

fn found(chat: &Conversation, query: &str) -> Vec<Block> {
    let found = chat
        .reactable()
        .unwrap_or_default()
        .found(query, chat.skin_tone);
    match found.is_empty() {
        true => Vec::new(),
        false => vec![Block {
            key: "results",
            label: words::matches_for(found.len(), query.trim()),
            emoji: found,
            note: None,
        }],
    }
}

enum Face {
    Icon(&'static str),
    Glyph(&'static str),
}

struct Entry {
    name: &'static str,
    face: Face,
}

fn entries() -> Vec<Entry> {
    let mut entries = vec![
        Entry {
            name: words::RECENT_EMOJI,
            face: Face::Icon("clock"),
        },
        Entry {
            name: words::CUSTOM_EMOJI,
            face: Face::Glyph(emoji::CUSTOM_GLYPH),
        },
    ];
    entries.extend(emoji::SECTIONS.iter().map(|section| Entry {
        name: section.name,
        face: Face::Glyph(section.glyph),
    }));
    entries
}

fn lit(chat: &Conversation, sheet: &Sheet) -> Option<usize> {
    let searching = !chat.picker.query.is_blank();
    if searching {
        return None;
    }
    let scroll = &chat.picker.scroll.0;
    let top = scroll.logical_scroll_top_index();
    let at_end = scroll.is_scrolled_to_end() == Some(true);
    let jumped = chat.picker.jump.as_ref().and_then(|jump| {
        let landed = jump.landed.get();
        let short_of_its_head = landed && at_end && top < sheet.head(jump.block);
        (!landed || short_of_its_head).then_some(jump.block)
    });
    Some(jumped.unwrap_or_else(|| sheet.block_of(top)))
}

fn jump(chat: &mut Conversation, block: usize, columns: usize, cx: &mut Context<Conversation>) {
    if !chat.picker.query.is_blank() {
        chat.picker.query.reset("");
    }
    let sheet = sheet(chat, columns);
    let head = sheet.head(block);
    let scroll = chat.picker.scroll.0.clone();
    chat.picker.jump = Some(Jump {
        block,
        landed: Default::default(),
    });
    chat.picker.cursor = (sheet.settle(head, head), 0);
    chat.picker.hovered = None;
    scroll.scroll_to_item_strict(head, ScrollStrategy::Top);
    cx.notify();
}

pub(crate) fn rail(
    chat: &Conversation,
    sheet: &Sheet,
    fit: Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let entries = entries();
    let lit = lit(chat, sheet);
    let columns = fit.columns;
    let orientation = match fit.touch {
        true => Orientation::Horizontal,
        false => Orientation::Vertical,
    };
    let rail = design::composite("chat-reaction-tabs", Role::TabList, words::EMOJI_CATEGORIES)
        .orientation(orientation)
        .wrap()
        .active(lit.unwrap_or(0), entries.len())
        .on_move(cx.processor(move |chat, block: usize, _, cx| jump(chat, block, columns, cx)));
    let items = rail.items();
    let rail = rail
        .build()
        .flex()
        .flex_none()
        .bg(theme.surface)
        .border_color(theme.border);
    let mut rail = match fit.touch {
        true => rail
            .overflow_x_scroll()
            .px(fit.inset)
            .py(px(TIGHT))
            .border_b_1(),
        false => rail
            .flex_col()
            .gap(px(HAIR))
            .px(px(TIGHT))
            .py(px(INSET))
            .overflow_y_scroll()
            .border_r_1(),
    };
    for (index, entry) in entries.into_iter().enumerate() {
        rail = rail.child(tab(index, entry, lit, fit, &items, theme, ladder));
    }
    rail.into_any_element()
}

fn tab(
    index: usize,
    entry: Entry,
    lit: Option<usize>,
    fit: Fit,
    items: &design::Items,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let chosen = lit == Some(index);
    let face = match entry.face {
        Face::Icon(icon) => design::icon(icon, ladder.icon).into_any_element(),
        Face::Glyph(glyph) => div().child(glyph).into_any_element(),
    };
    let glyph = match fit.touch {
        true => design::Type::size(design::text::TITLE),
        false => design::Type::size(design::text::BODY),
    };
    let theme = *theme;
    let tab = div()
        .id(format!("chat-reaction-tab-{}", entry.name))
        .size(fit.cell)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_type(glyph)
        .text_color(theme.muted)
        .aria_label(entry.name)
        .aria_selected(chosen)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface_raised))
        .when(chosen, |tab| {
            tab.bg(theme.surface_raised).text_color(theme.foreground)
        })
        .child(face);
    items.item(index, tab, Role::Tab).into_any_element()
}

pub(crate) fn top(
    chat: &Conversation,
    seq: u64,
    key: String,
    fit: Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let query = chat.picker.query.text();
    let custom = chat.reactable().unwrap_or_default();
    let found = custom.found(&query, chat.skin_tone);
    let query = query.trim();
    let said = (!query.is_empty()).then(|| match found.len() {
        0 => words::no_emoji_matches(query),
        count => words::matches_for(count, query),
    });
    let told = chat
        .picker
        .told
        .tells("chat-reaction-told", said.map(Said::polite), cx);
    let first = found.into_iter().next();
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(TIGHT))
        .p(fit.inset)
        .child(
            search(chat, (seq, first), key, cx, theme, ladder)
                .flex_1()
                .min_w(px(0.)),
        )
        .child(tone_button(chat, cx, theme, ladder))
        .child(told)
        .into_any_element()
}

fn search(
    chat: &Conversation,
    (seq, first): (u64, Option<String>),
    key: String,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let input = Input::new(key, &chat.picker.query, words::FIND_EMOJI)
        .placeholder(words::SEARCH_EMOJI)
        .on_change(cx.listener(|chat, _: &view::wire::TextChange, _, _| chat.picker.searched()));
    let input = match first.filter(|_| chat.may_write()) {
        Some(first) => input.on_submit(cx.listener(move |chat, _: &(), _, cx| {
            cx.notify();
            chat.react(seq, first.clone(), true, cx)
        })),
        None => input,
    };
    design::field(input, ladder, theme)
        .lead("search")
        .into_element()
}

fn tone_button(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.picker.toning = !chat.picker.toning;
        cx.notify();
    });
    let glyph = div()
        .text_type(design::Type::size(design::text::SECTION))
        .child(emoji::hand(chat.skin_tone));
    let button = design::icon_button(
        "chat-reaction-tone",
        glyph,
        words::SKIN_TONE,
        ladder,
        theme,
        flip,
    )
    .opened(chat.picker.toning);
    match chat.picker.toning {
        true => button.bg(theme.surface_raised),
        false => button,
    }
}

pub(crate) fn tones(
    chat: &Conversation,
    fit: Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Option<AnyElement> {
    if !chat.picker.toning {
        return None;
    }
    let count = emoji::TONES.len();
    let picked = chat.skin_tone.min(count - 1);
    let tones = design::composite("chat-reaction-tones", Role::RadioGroup, words::SKIN_TONE)
        .orientation(Orientation::Horizontal)
        .wrap()
        .active(picked, count)
        .on_move(cx.processor(|chat, tone: usize, _, cx| chat.pick_tone(tone, cx)))
        .on_press(cx.listener(|chat, press: &design::Press, _, cx| {
            chat.picker.toning = false;
            chat.pick_tone(press.index, cx)
        }));
    let items = tones.items();
    let mut tones = tones.build().flex().flex_none().gap(px(HAIR));
    for tone in 0..count {
        tones = tones.child(tone_choice(tone, picked, fit, &items, theme));
    }
    let row = div().flex_none().px(fit.inset).pb(px(INSET));
    let row = match fit.touch {
        true => row.flex().justify_center().child(tones),
        false => row
            .flex()
            .items_center()
            .justify_between()
            .gap(px(INSET))
            .child(design::quiet(words::SKIN_TONE, theme))
            .child(tones),
    };
    Some(row.into_any_element())
}

fn tone_choice(
    tone: usize,
    picked: usize,
    fit: Fit,
    items: &design::Items,
    theme: &Theme,
) -> AnyElement {
    let chosen = tone == picked;
    let theme = *theme;
    let choice = div()
        .id(ElementId::Name(format!("chat-reaction-tone-{tone}").into()))
        .size(fit.cell)
        .flex()
        .items_center()
        .justify_center()
        .text_type(fit.glyph)
        .aria_label(words::SKIN_TONES[tone])
        .aria_toggled(chosen.into())
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface_raised))
        .when(chosen, |choice| choice.bg(theme.surface_raised))
        .child(emoji::hand(tone));
    items
        .item(tone, choice, Role::RadioButton)
        .into_any_element()
}

fn active(chat: &Conversation, sheet: &Sheet) -> (usize, usize) {
    let line = sheet.settle(chat.picker.cursor.0, chat.picker.cursor.0);
    let cell = chat
        .picker
        .cursor
        .1
        .min(sheet.cells(line).len().saturating_sub(1));
    (line, cell)
}

pub(crate) fn list(
    chat: &Conversation,
    seq: u64,
    sheet: &Rc<Sheet>,
    fit: Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if sheet.lines.is_empty() {
        return nothing(chat, cx, theme, ladder);
    }
    let (line, cell) = active(chat, sheet);
    let scroll = chat.picker.scroll.0.clone();
    let (moved, celled, pressed) = (sheet.clone(), sheet.clone(), sheet.clone());
    let reveal = scroll.clone();
    let touch = fit.touch;
    let grid = design::composite("chat-reaction-grid", Role::Grid, words::EMOJI)
        .active(line, sheet.lines.len())
        .cells(cell)
        .track_scroll(&scroll)
        .on_move(cx.processor(move |chat, to: usize, _, cx| {
            let from = moved.settle(chat.picker.cursor.0, chat.picker.cursor.0);
            let line = moved.settle(from, to);
            reveal.scroll_to_item(line, ScrollStrategy::Nearest);
            let last = moved.cells(line).len().saturating_sub(1);
            chat.picker.cursor = (line, chat.picker.cursor.1.min(last));
            chat.picker.hovered = None;
            cx.notify();
        }))
        .on_move_cell(cx.processor(move |chat, step: design::CellStep, _, cx| {
            let line = celled.settle(chat.picker.cursor.0, chat.picker.cursor.0);
            let last = celled.cells(line).len().saturating_sub(1);
            chat.picker.cursor = (line, step.land(chat.picker.cursor.1, last));
            chat.picker.hovered = None;
            cx.notify();
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            let cell = press.cell.unwrap_or(chat.picker.cursor.1);
            let Some(emoji) = pressed.cells(press.index).get(cell).cloned() else {
                return;
            };
            if chat.may_write() {
                cx.notify();
                chat.pick_reaction(seq, emoji, touch, cx);
            }
        }));
    let items = grid.items();
    let grid = grid.build().flex_1().min_h(px(0.)).flex().flex_col();
    let pen = Pen {
        entity: cx.weak_entity(),
        items,
        fit,
        theme: *theme,
        ladder: *ladder,
        custom: chat.custom.clone(),
        may_write: chat.may_write(),
        holds_account: chat.holds_account(),
        active: (line, cell),
    };
    let rows = sheet.clone();
    let landed = chat.picker.jump.as_ref().map(|jump| jump.landed.clone());
    let lines = uniform_list(
        "chat-reaction-list",
        sheet.lines.len(),
        move |range, _, _| {
            if let Some(landed) = &landed {
                landed.set(true);
            }
            range
                .map(|index| pen.line(&rows, index))
                .collect::<Vec<_>>()
        },
    )
    .track_scroll(&scroll)
    .flex_1()
    .min_h(px(0.))
    .px(fit.inset);
    grid.child(lines).into_any_element()
}

fn nothing(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let query = chat.picker.query.text();
    let state = design::empty_state(
        "chat-reaction-none",
        "search-x",
        words::no_emoji_matches(query.trim()),
        "",
        ladder,
        theme,
    );
    let name = query.trim().trim_matches(':').to_lowercase();
    let named = crate::custom::is_name(&name);
    let may_add = named && chat.holds_account() && chat.reactable().is_some();
    if !may_add {
        return state.into_any_element();
    }
    let label = words::add_named(&name);
    let add = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        cx.notify();
        chat.add_emoji(Some(name.clone()), cx)
    });
    state
        .child(
            div()
                .mt(px(INSET))
                .child(design::button("chat-emoji-add-named", label, ladder, theme, add).small()),
        )
        .into_any_element()
}

fn shown(chat: &Conversation, sheet: &Sheet, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let (line, cell) = active(chat, sheet);
    let emoji = chat
        .picker
        .hovered
        .clone()
        .or_else(|| sheet.cells(line).get(cell).cloned())?;
    let (title, caption) = match emoji::described(&emoji) {
        Some((title, section)) => (title, section),
        None => (emoji.clone(), words::CUSTOM_EMOJI),
    };
    let big = design::Type::size(design::rem(design::height::touch::ICON_EMPTY as _));
    let words = div()
        .flex()
        .flex_col()
        .min_w(px(0.))
        .child(
            div()
                .text_type(ladder.label)
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(caption),
        );
    let shown = div()
        .id("chat-reaction-shown")
        .flex_none()
        .flex()
        .items_center()
        .gap(px(APART))
        .px(px(APART))
        .py(px(INSET))
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(div().text_type(big).child(chat.custom.glyph(&emoji, big)))
        .child(words);
    Some(shown.into_any_element())
}

#[derive(Clone)]
struct Pen {
    entity: WeakEntity<Conversation>,
    items: design::Items,
    fit: Fit,
    theme: Theme,
    ladder: Ladder,
    custom: crate::custom::Custom,
    may_write: bool,
    holds_account: bool,
    active: (usize, usize),
}

impl Pen {
    fn line(&self, sheet: &Sheet, index: usize) -> AnyElement {
        match sheet.lines[index] {
            Line::Head(block) => self.head(&sheet.blocks[block]),
            Line::Note(block) => self.note(&sheet.blocks[block]),
            Line::Cells { block, from } => self.cells(sheet, index, &sheet.blocks[block], from),
        }
    }

    fn head(&self, block: &Block) -> AnyElement {
        let head = div()
            .id(format!("chat-reaction-{}-head", block.key))
            .h(self.fit.cell)
            .flex()
            .items_center()
            .justify_between()
            .text_type(self.ladder.caption)
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.muted)
            .role(Role::Heading)
            .aria_level(2)
            .child(block.label.clone());
        let adds = block.key == "custom";
        match adds {
            true => head.child(self.add()).into_any_element(),
            false => head.into_any_element(),
        }
    }

    fn add(&self) -> impl IntoElement {
        let entity = self.entity.clone();
        let add = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            entity
                .update(app, |chat, cx| {
                    cx.notify();
                    chat.add_emoji(None, cx)
                })
                .ok();
        };
        design::button(
            "chat-emoji-add",
            words::ADD_EMOJI,
            &self.ladder,
            &self.theme,
            add,
        )
        .kind(design::Kind::Quiet)
        .small()
        .enabled(self.holds_account)
    }

    fn note(&self, block: &Block) -> AnyElement {
        div()
            .id(format!("chat-reaction-{}-note", block.key))
            .h(self.fit.cell)
            .flex()
            .items_center()
            .child(design::quiet(block.note.unwrap_or_default(), &self.theme))
            .into_any_element()
    }

    fn cells(&self, sheet: &Sheet, index: usize, block: &Block, from: usize) -> AnyElement {
        let cells = sheet
            .cells(index)
            .iter()
            .enumerate()
            .map(|(column, emoji)| self.cell(block.key, emoji, (index, column)));
        div()
            .id(format!(
                "chat-reaction-{}-row-{}",
                block.key,
                from / sheet.columns
            ))
            .role(Role::Row)
            .h(self.fit.cell)
            .flex()
            .gap(self.fit.gap)
            .children(cells)
            .into_any_element()
    }

    fn cell(&self, key: &str, emoji: &str, (index, column): (usize, usize)) -> AnyElement {
        let active = self.active == (index, column);
        let id = format!("chat-reaction-{key}-{emoji}");
        let theme = self.theme;
        let face = div()
            .id(id.clone())
            .size(self.fit.cell)
            .flex()
            .items_center()
            .justify_center()
            .text_type(self.fit.glyph)
            .role(Role::Button)
            .aria_label(words::react_with(emoji))
            .child(self.custom.glyph(emoji, self.fit.glyph));
        let face = match self.may_write {
            true => {
                let face = face
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_raised))
                    .when(active, |face| face.bg(theme.surface_raised));
                let face = match self.fit.touch {
                    true => face,
                    false => face.on_hover(self.hover(emoji)),
                };
                self.items.cell(index, column, face, Role::Button)
            }
            false => face.opacity(0.4).aria_disabled(true),
        };
        div()
            .id(format!("{id}-cell"))
            .role(Role::GridCell)
            .child(face)
            .into_any_element()
    }

    fn hover(&self, emoji: &str) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let entity = self.entity.clone();
        let emoji = emoji.to_owned();
        move |entered: &bool, _: &mut Window, app: &mut App| {
            let (entered, emoji) = (*entered, emoji.clone());
            entity
                .update(app, move |chat, cx| {
                    chat.picker.hover(emoji, entered);
                    cx.notify();
                })
                .ok();
        }
    }
}
