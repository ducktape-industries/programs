//! What the attach button opens, drawn: the row to this device's files and a grid of the files the
//! conversation already has. Under a finger it is a sheet with that row at its top. Under a pointer it
//! is a card over the button that grows upwards as its files come, so there the row is at its foot,
//! which stands still.
use std::rc::Rc;

use conversations_contract::AttachedIn;
use conversations_contract::message::Attachment;
use view::design::{Further, Ladder, placeholder};
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Edges, Point, Rems, Stateful, Toggled};

use crate::attach::Tile;
use crate::attach::gallery::pictured;
use crate::attach::picking::{DEVICE, Lines, Picking};
use crate::{Conversation, words};

const TILE: f64 = 84.;
const GAP: f64 = design::spacing::XS;
const INSET: f64 = design::spacing::SM;
const ACROSS: usize = 4;
const ACROSS_A_PHONE: usize = 3;
const HAIRLINES: f64 = 2.;
const TILE_ON_A_PHONE: Rems = design::rem(64.);
const SEEN: Rems = design::rem((TILE + GAP) * 2.4);
const OVER_THE_BUTTON: Rems = design::rem(design::height::CONTROL / 2.);
const DETENTS: [f32; 2] = [0.6, 1.0];
const TAKEN: Rems = design::rem(20.);
const TAKEN_MARK: Rems = design::rem(13.);
const NAMED: Rems = design::rem(22.);
const COMING_ON_A_PHONE: usize = 6;

#[derive(Clone, Copy)]
struct Fit {
    across: usize,
    side: Pixels,
    gap: Pixels,
}

fn across(room: f32, side: f32, gap: f32, most: usize) -> usize {
    (((room + gap) / (side + gap)).floor().max(1.) as usize).min(most)
}

pub(super) fn over(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), window, cx| {
        chat.close_picking(window);
        cx.notify();
    });
    let card = card(chat, cx, theme, ladder);
    modal_overlay("chat-attach-overlay", words::ATTACH, screen, card)
        .fit_base(chat.fits_frame())
        .on_dismiss(dismiss)
        .into_any_element()
}

fn card(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let picking = chat.picking.as_ref()?;
    let pixels = |size: f64| chat.layout.pixels(design::rem(size));
    let (side, gap) = (pixels(TILE), pixels(GAP));
    let around = pixels(INSET * 2.) + pixels(HAIRLINES);
    let margins = pixels(INSET * 2.);
    let across = cx.measure(move |size| {
        let room = f32::from(size.width) - margins - around;
        across(room, side, gap, ACROSS)
    });
    let wide = (side + gap) * across as f32 - gap + around;
    let fit = Fit {
        across,
        side: px(side),
        gap: px(gap),
    };
    let grid = grid(chat, picking, &fit, cx, theme, ladder)
        .px(design::space::SM)
        .pb(design::space::SM)
        .min_h_0()
        .max_h(SEEN);
    let device = div()
        .id(DEVICE)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .w_full()
        .min_h(design::size::CONTROL)
        .px(design::space::XS)
        .role(Role::Button)
        .aria_label(words::FROM_THIS_DEVICE)
        .focusable()
        .hover(|row| row.bg(theme.surface_raised))
        .on_click(from_the_device(cx))
        .child(design::icon("folder-open", ladder.icon_row).text_color(theme.muted))
        .child(words::FROM_THIS_DEVICE);
    let device = design::focus_shown(device, theme, |row| row);
    let foot = div()
        .flex_none()
        .p(design::space::SM)
        .border_t_1()
        .border_color(theme.border)
        .child(device);
    let card = div()
        .id("chat-attach-card")
        .flex()
        .flex_col()
        .w(px(wide))
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .text_type(ladder.body)
        .shadow_lg()
        .occlude()
        .child(heading(theme, ladder).px(design::space::SM))
        .child(grid)
        .child(foot);
    let card = fitted(card, move |screen, style| {
        style.max_h(screen.height - px(margins))
    });
    let beside = px(chat.layout.pixels(OVER_THE_BUTTON));
    let above = beside + px(chat.layout.pixels(design::space::XS));
    let (x, y) = picking.at;
    let popup = anchored()
        .position(Point { x: px(x), y: px(y) })
        .position_mode(AnchoredPositionMode::Window)
        .snap_to_window_with_margin(Edges::all(design::space::SM))
        .anchor(Anchor::BottomRight)
        .offset(Point {
            x: beside,
            y: -above,
        });
    Some(popup.child(card).into_any_element())
}

pub(super) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let picking = chat.picking.as_ref()?;
    let close = cx.listener(|chat, _: &(), window, cx| {
        chat.close_picking(window);
        cx.notify();
    });
    let gap = chat.layout.pixels(design::space::XS);
    let inset = chat.layout.pixels(design::space::BLOCK);
    let least = chat.layout.pixels(TILE_ON_A_PHONE);
    let room = cx.measure(move |size| f32::from(size.width) - 2. * inset);
    let across = across(room, least, gap, ACROSS_A_PHONE);
    let gaps = gap * across.saturating_sub(1) as f32;
    let fit = Fit {
        across,
        side: px(((room - gaps) / across as f32).floor()),
        gap: px(gap),
    };
    let device = design::sheet_row(
        DEVICE,
        words::FROM_THIS_DEVICE,
        ladder,
        theme,
        from_the_device(cx),
    );
    let grid = grid(chat, picking, &fit, cx, theme, ladder)
        .px(design::space::BLOCK)
        .pb(design::space::BLOCK)
        .flex_1()
        .min_h_0();
    let body = div()
        .id("chat-attach")
        .size_full()
        .flex()
        .flex_col()
        .child(device.icon("folder-open"))
        .child(heading(theme, ladder).px(design::space::BLOCK))
        .child(grid);
    Some(
        design::sheet("chat-attach-sheet", words::ATTACH, ladder, theme)
            .detents(DETENTS)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}

fn from_the_device(
    cx: &mut Context<Conversation>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.pick_from_the_device(window, cx);
        cx.notify();
    })
}

fn heading(theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex_none()
        .py(design::space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::ALREADY_HERE)
}

fn grid(
    chat: &Conversation,
    picking: &Picking,
    fit: &Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let contents = picking.contents();
    let files = files(chat, picking, &contents, *fit, cx, theme, ladder);
    let listed = &picking.kept;
    let further = super::further(listed);
    let id = "chat-attach-said";
    let line = ladder.secondary;
    let said = match (listed.is_loading(), contents.is_empty(), further) {
        (true, ..) if ladder.touch => Some(
            design::coming(id, words::OPENING, ladder, theme)
                .inset()
                .names(design::Lead::Icon, COMING_ON_A_PHONE)
                .build(),
        ),
        (true, ..) => {
            let bar = placeholder::line(line, placeholder::CAPTION, theme.surface_raised);
            let opening = placeholder::region(id, words::OPENING, bar);
            Some(design::announced(opening).aria_value(words::OPENING))
        }
        (false, true, Further::Ended) => Some(
            div()
                .id(id)
                .min_h(line.line_h())
                .text_type(line)
                .text_color(theme.muted)
                .child(words::NO_FILES_HERE),
        ),
        _ => None,
    };
    let more = cx.listener(|chat, _: &ClickEvent, _, cx| chat.more_to_attach(cx));
    let is_offered = !matches!(further, Further::Refused(_));
    let more = design::show_more(
        further,
        ("chat-attach-more", say!(files)),
        ladder,
        theme,
        more,
    )
    .map(|more| more.when(is_offered, |more| more.px(px(0.))));
    div()
        .id("chat-attach-kept")
        .flex()
        .flex_col()
        .gap(fit.gap)
        .overflow_y_scroll()
        .track_scroll(&picking.scroll)
        .children(files)
        .children(said)
        .children(more)
}

fn files(
    chat: &Conversation,
    picking: &Picking,
    contents: &[&AttachedIn],
    fit: Fit,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let lines = Lines {
        count: contents.len(),
        across: fit.across,
    };
    if lines.count == 0 {
        return None;
    }
    let active = lines.stands(picking.cursor);
    let offered: Rc<[Attachment]> = contents.iter().map(|kept| kept.file.clone()).collect();
    let grid = design::composite("chat-attach-files", Role::Grid, words::ALREADY_HERE)
        .active(active.0, lines.len())
        .cells(active.1)
        .on_move(cx.processor(move |chat, line: usize, _, cx| {
            if let Some(picking) = &mut chat.picking {
                picking.moves_to(line, fit.side + fit.gap);
                cx.notify();
            }
        }))
        .on_move_cell(cx.processor(move |chat, step: design::CellStep, _, cx| {
            if let Some(picking) = &mut chat.picking {
                let (line, cell) = lines.stands(picking.cursor);
                picking.cursor = (line, step.land(cell, lines.last(line)));
                cx.notify();
            }
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            let Some(picking) = &mut chat.picking else {
                return;
            };
            let cell = press.cell.unwrap_or(lines.stands(picking.cursor).1);
            picking.cursor = (press.index, cell);
            if let Some(file) = offered.get(press.index * lines.across + cell) {
                chat.toggle_kept(file, cx);
            }
            cx.notify();
        }));
    let items = grid.items();
    let mut rows = Vec::new();
    for (line, row) in contents.chunks(fit.across).enumerate() {
        let tiles: Vec<_> = (row.iter().enumerate())
            .map(|(cell, kept)| {
                let is_known = chat.files().kept(&kept.file).is_some();
                let face = tile(chat, picking, kept, is_known, &fit, theme, ladder);
                let face = match is_known {
                    true => items.cell(line, cell, face, Role::Button),
                    false => design::item(face, Role::Button, active == (line, cell)),
                };
                div()
                    .id(("chat-attach-cell", line * fit.across + cell))
                    .role(Role::GridCell)
                    .child(design::pressed(face, ladder))
            })
            .collect();
        let row = div()
            .id(("chat-attach-row", line))
            .role(Role::Row)
            .flex()
            .flex_none()
            .gap(fit.gap)
            .children(tiles);
        rows.push(row);
    }
    Some(
        grid.children(rows)
            .build()
            .flex()
            .flex_col()
            .flex_none()
            .gap(fit.gap),
    )
}

fn tile(
    chat: &Conversation,
    picking: &Picking,
    kept: &AttachedIn,
    is_known: bool,
    fit: &Fit,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let file = &kept.file;
    let is_taken = chat.on_the_draft(&picking.target, file).is_some();
    let files = chat.files();
    let is_a_voice = files.shown(file).is_some_and(|shown| shown.voice.is_some());
    let glyph = match (is_a_voice, files.plays_video(file)) {
        (true, _) => "mic",
        (false, true) => "film",
        (false, false) => "file",
    };
    let named = |said: String, is_whole: bool| {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(design::space::XXS)
            .p(design::space::XS)
            .child(design::icon(glyph, NAMED).text_color(theme.muted))
            .child(
                div()
                    .max_w_full()
                    .map(|said| match is_whole {
                        true => said.text_center(),
                        false => said.truncate(),
                    })
                    .text_type(ladder.secondary)
                    .child(said),
            )
            .into_any_element()
    };
    let picture = pictured(None, files.picture(file).as_ref());
    let content = match (picture, files.tile(file)) {
        (Some((picture, _)), _) => picture
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        (None, Tile::Opening) => div().into_any_element(),
        (None, Tile::Missing) => named(words::FILE_MISSING.to_owned(), true),
        (None, Tile::Failed) => named(words::FILE_FAILED.to_owned(), true),
        (None, Tile::Video(_) | Tile::NoPicture) => named(file.name.clone(), false),
    };
    let heard = words::with_state(&file.name, files.tile(file).said().as_deref());
    let mark = is_taken.then(|| {
        div()
            .absolute()
            .top(design::space::XS)
            .right(design::space::XS)
            .flex()
            .items_center()
            .justify_center()
            .size(TAKEN)
            .rounded_full()
            .border_1()
            .border_color(theme.background)
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .child(design::icon("check", TAKEN_MARK))
    });
    let toggled = match is_taken {
        true => Toggled::True,
        false => Toggled::False,
    };
    let name = format!(
        "chat-attach-kept/{}/{}",
        abi::hex(&file.snapshot),
        file.path
    );
    div()
        .id(ElementId::Name(name.into()))
        .relative()
        .flex_none()
        .size(fit.side)
        .overflow_hidden()
        .bg(theme.surface_raised)
        .aria_label(heard)
        .aria_toggled(toggled)
        .aria_disabled(!is_known)
        .when(is_taken, |tile| {
            tile.border_2()
                .border_color(theme.primary)
                .p(design::space::HAIR)
                .bg(theme.background)
        })
        .child(content)
        .children(mark)
}
