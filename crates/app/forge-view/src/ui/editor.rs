//! The editor's parts on the desktop: the open files' tabs, a file's
//! toolbar and find bar, its lines whose names go to their definitions, the
//! outline beside them, and an edit's text and its commit.
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::wire::{
    self,
    keyboard::{Key, Named},
};
use view::{
    AnchoredPositionMode, Div, Edges, HighlightStyle, InteractiveText, Point, Stateful, StyledText,
    UnderlineStyle,
};

use crate::Forge;
use crate::blob::Lines;
use crate::editor::{Definition, Destination, Found, Pointed, found, words};
use crate::resolve::Opened;
use crate::ui::components::{button, heading, id, path_text, quiet, ref_label, short_hex};
use markdown::highlight::{self, Token};
use symbols::Item;

const TAB_H: Pixels = px(34.);
const OUTLINE_W: Pixels = px(248.);
const CARD_W: Pixels = px(420.);
const MONO_DIGIT_EM: f32 = 0.6;

fn file_name(path: &[u8]) -> String {
    let text = path_text(path);
    text.rsplit('/').next().unwrap_or(&text).to_owned()
}

pub(crate) fn tabs(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let open = forge.editor_tabs();
    if open.is_empty() {
        return None;
    }
    let showing = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
    let editing = forge.editor.edit.as_ref().map(|edit| edit.path.clone());
    let at = open
        .iter()
        .position(|tab| showing.as_deref() == Some(&tab.path[..]))
        .unwrap_or_default();
    let mut list = design::composite(id("forge-editor-tabs"), Role::TabList, "Open files")
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, open.len())
        .on_move(cx.processor(|forge, index: usize, _, cx| forge.pick_tab(index, cx)))
        .on_press(cx.processor(|forge, index: usize, _, cx| forge.pick_tab(index, cx)))
        .build()
        .flex()
        .flex_none()
        .h(TAB_H)
        .overflow_x_scroll()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface);
    for (index, tab) in open.iter().enumerate() {
        let name = file_name(&tab.path);
        let selected = index == at && showing.is_some();
        let edited = editing.as_deref() == Some(&tab.path[..]);
        let pick = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.pick_tab(index, cx));
        let close = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.close_tab(index, cx));
        let label = design::tab(
            id(format!("forge-editor-tab-{index}")),
            name.clone(),
            selected,
            ladder,
            theme,
            pick,
        )
        .h_full()
        .pl(space::MD)
        .pr(space::XXS)
        .text_size(design::text::SECONDARY)
        .font_weight(view::FontWeight::NORMAL)
        .when(!tab.pinned, |label| label.italic());
        let cell = div()
            .id(id(format!("forge-editor-file-{index}")))
            .flex()
            .flex_none()
            .items_center()
            .h_full()
            .pr(space::XXS)
            .border_r_1()
            .border_color(theme.border)
            .when(selected, |cell| cell.bg(theme.background))
            .child(design::item(label, Role::Tab, index == at))
            .when(edited, |cell| {
                cell.child(
                    div()
                        .size(px(8.))
                        .mx(space::XXS)
                        .rounded_full()
                        .bg(theme.foreground),
                )
            })
            .child(
                design::icon_button(
                    id(format!("forge-editor-tab-close-{index}")),
                    design::icon("x", design::text::SECONDARY),
                    format!("Close {name}"),
                    ladder,
                    theme,
                    close,
                )
                .enabled(!edited),
            );
        list = list.child(cell);
    }
    Some(list.into_any_element())
}

pub(crate) fn toolbar(
    forge: &Forge,
    path: &[u8],
    oid: &str,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let editing = forge.edit_here(path).is_some();
    let edited_on = forge
        .editor
        .edit
        .as_ref()
        .filter(|edit| edit.path == path && !editing)
        .map(|edit| ref_label(&edit.rev));
    let back = cx.listener(|forge, _: &ClickEvent, _, cx| forge.step_trail(true, cx));
    let forward = cx.listener(|forge, _: &ClickEvent, _, cx| forge.step_trail(false, cx));
    let bar = div()
        .id(id("forge-blob-header"))
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .px(space::SM)
        .py(space::XXS)
        .border_b_1()
        .border_color(theme.border)
        .child(
            design::icon_button(
                id("forge-editor-back"),
                design::icon("arrow-left", design::text::BODY),
                "Back",
                ladder,
                theme,
                back,
            )
            .enabled(!forge.editor.back.is_empty()),
        )
        .child(
            design::icon_button(
                id("forge-editor-forward"),
                design::icon("arrow-right", design::text::BODY),
                "Forward",
                ladder,
                theme,
                forward,
            )
            .enabled(!forge.editor.forward.is_empty()),
        )
        .child(
            heading(id("forge-blob-title"), path_text(path), 2, theme)
                .ml(space::XS)
                .text_size(design::text::BODY),
        )
        .child(quiet(short_hex(oid), theme))
        .child(div().flex_1());
    if editing {
        let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_edit(cx));
        let commit = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_commit_form(cx));
        return bar
            .child(quiet("Editing", theme))
            .child(
                button(id("forge-edit-cancel"), "Cancel", ladder, theme, cancel)
                    .kind(Kind::Quiet)
                    .small(),
            )
            .child(
                button(id("forge-edit-commit"), "Commit…", ladder, theme, commit)
                    .kind(Kind::Primary)
                    .small(),
            );
    }
    if let Some(rev) = edited_on {
        let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| forge.cancel_edit(cx));
        return bar.child(quiet(format!("Edited on {rev}"), theme)).child(
            button(
                id("forge-edit-cancel"),
                "Discard edit",
                ladder,
                theme,
                cancel,
            )
            .kind(Kind::Quiet)
            .small(),
        );
    }
    let find = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_find(cx));
    let outline = cx.listener(|forge, _: &ClickEvent, _, cx| forge.toggle_outline(cx));
    let edit = cx.listener(|forge, _: &ClickEvent, _, cx| forge.edit_file(cx));
    let is_text = forge.open_is_text();
    let no_edit_open = forge.editor.edit.is_none();
    let bar = bar
        .child(design::icon_button(
            id("forge-editor-find"),
            design::icon("search", design::text::BODY),
            "Find in file",
            ladder,
            theme,
            find,
        ))
        .child(
            design::icon_button(
                id("forge-editor-outline"),
                design::icon("list-tree", design::text::BODY),
                "Outline",
                ladder,
                theme,
                outline,
            )
            .toggled(forge.editor.outline)
            .when(forge.editor.outline, |toggle| {
                toggle.bg(theme.surface_raised).text_color(theme.foreground)
            }),
        );
    if !is_text {
        return bar;
    }
    bar.child(
        button(id("forge-editor-edit"), "Edit", ladder, theme, edit)
            .kind(Kind::Outline)
            .small()
            .enabled(no_edit_open),
    )
}

fn claimed(key: Named) -> wire::KeyClaim {
    wire::KeyClaim {
        key: Key::Named(key),
        modifiers: Default::default(),
        command: false,
    }
}

pub(crate) fn find_bar(
    field: &TextField,
    found_lines: Rc<Vec<usize>>,
    at: usize,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let count = found_lines.len();
    let step = |forward: bool| {
        let lines = found_lines.clone();
        move |forge: &mut Forge, cx: &mut Context<Forge>| forge.find_step(forward, &lines, cx)
    };
    let (up_step, down_step, next_step) = (step(false), step(true), step(true));
    let up = cx.listener(move |forge, _: &ClickEvent, _, cx| up_step(forge, cx));
    let down = cx.listener(move |forge, _: &ClickEvent, _, cx| down_step(forge, cx));
    let next = cx.listener(move |forge, _: &(), _, cx| next_step(forge, cx));
    let escape = cx.listener(|forge, event: &KeyDownEvent, _, cx| {
        if event.keystroke.key == "escape" {
            forge.close_find(cx);
        }
    });
    let close = cx.listener(|forge, _: &ClickEvent, _, cx| forge.close_find(cx));
    let said = match (count, field.is_blank()) {
        (_, true) => String::new(),
        (0, false) => "No results".to_owned(),
        (count, false) => format!("{} of {count}", at % count + 1),
    };
    div()
        .id(id("forge-find"))
        .flex()
        .flex_none()
        .items_center()
        .gap(space::XS)
        .px(space::SM)
        .py(space::XXS)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(
            div().w(px(280.)).child(
                design::field(
                    view::Input::new(id("forge-find-field"), field, "Find in file")
                        .placeholder("Find in file")
                        .claims([claimed(Named::Escape)])
                        .on_key(escape)
                        .on_submit(next),
                    ladder,
                    theme,
                )
                .lead("search"),
            ),
        )
        .child(
            div()
                .min_w(px(72.))
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(said),
        )
        .child(
            design::icon_button(
                id("forge-find-previous"),
                design::icon("chevron-up", design::text::BODY),
                "Previous match",
                ladder,
                theme,
                up,
            )
            .enabled(count > 0),
        )
        .child(
            design::icon_button(
                id("forge-find-next"),
                design::icon("chevron-down", design::text::BODY),
                "Next match",
                ladder,
                theme,
                down,
            )
            .enabled(count > 0),
        )
        .child(div().flex_1())
        .child(design::icon_button(
            id("forge-find-close"),
            design::icon("x", design::text::BODY),
            "Close find",
            ladder,
            theme,
            close,
        ))
}

fn merged(base: HighlightStyle, over: HighlightStyle) -> HighlightStyle {
    HighlightStyle {
        color: over.color.or(base.color),
        background_color: over.background_color.or(base.background_color),
        font_weight: over.font_weight.or(base.font_weight),
        font_style: over.font_style.or(base.font_style),
        underline: over.underline.or(base.underline),
        ..base
    }
}

fn layered(
    tokens: &[(Range<usize>, Token)],
    marks: &[(Range<usize>, HighlightStyle)],
    theme: &Theme,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let spans: Vec<(Range<usize>, HighlightStyle)> = tokens
        .iter()
        .map(|(range, token)| (range.clone(), highlight::style(*token, theme)))
        .chain(marks.iter().cloned())
        .collect();
    let cuts: BTreeSet<usize> = spans
        .iter()
        .flat_map(|(range, _)| [range.start, range.end])
        .collect();
    let cuts: Vec<usize> = cuts.into_iter().collect();
    cuts.windows(2)
        .filter_map(|pair| {
            let piece = pair[0]..pair[1];
            let covering: Vec<HighlightStyle> = spans
                .iter()
                .filter(|(range, _)| range.start <= piece.start && piece.end <= range.end)
                .map(|(_, style)| *style)
                .collect();
            if covering.is_empty() {
                return None;
            }
            Some((
                piece,
                covering.into_iter().fold(HighlightStyle::default(), merged),
            ))
        })
        .collect()
}

#[allow(
    clippy::too_many_arguments,
    reason = "the open file's lines, items and name ride beside the theme into the list's painter"
)]
pub(crate) fn code(
    forge: &Forge,
    path: &[u8],
    oid: &str,
    lines: Rc<Lines>,
    items: Rc<Vec<Item>>,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let count = lines.rows.len();
    let digit = design::type_scale::SECONDARY as f32 * MONO_DIGIT_EM;
    let gutter = design::rem(f64::from(count.to_string().len() as f32 * digit)) + space::BLOCK;
    let rust = markdown::highlight::language_of(&path_text(path)) == Some("rust");
    let wanted = forge
        .editor
        .find
        .as_ref()
        .map(TextField::text)
        .unwrap_or_default();
    let matches = Rc::new(found(&lines.rows, &wanted));
    let current = (!matches.is_empty()).then(|| forge.editor.found_at % matches.len());
    let pointed = forge.editor.pointed.clone();
    let target = forge.editor.line;
    let marked = forge.marked_lines(path);
    let this = cx.weak_entity();
    let opened = Rc::new(Opened {
        path: Rc::from(path),
        oid: Rc::from(oid),
        lines: lines.clone(),
        items,
    });
    let theme = *theme;
    let list = crate::ui::components::rows(
        "forge-blob-lines",
        count,
        None,
        Some(&forge.editor.scroll),
        move |index| {
            let row = &lines.rows[index];
            let tokens = &lines.tokens[index];
            let keyword = |word: &Range<usize>| {
                tokens.iter().any(|(range, token)| {
                    *token == Token::Keyword && range.start <= word.start && word.end <= range.end
                })
            };
            let names: Vec<Range<usize>> = match rust {
                true => words(row, tokens)
                    .into_iter()
                    .filter(|word| !keyword(word))
                    .collect(),
                false => Vec::new(),
            };
            let mut marks: Vec<(Range<usize>, HighlightStyle)> = matches
                .iter()
                .enumerate()
                .filter(|(_, (line, _))| *line == index)
                .map(|(at, (_, range))| {
                    let wash = match Some(at) == current {
                        true => theme.warning,
                        false => theme.warning_soft,
                    };
                    let style = HighlightStyle {
                        background_color: Some(wash),
                        ..Default::default()
                    };
                    (range.clone(), style)
                })
                .collect();
            if let Some(pointed) = pointed.as_ref().filter(|pointed| pointed.line == index + 1) {
                marks.push((
                    pointed.word.clone(),
                    HighlightStyle {
                        color: Some(theme.link),
                        background_color: Some(theme.accent_soft),
                        underline: Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(theme.link),
                            wavy: false,
                        }),
                        ..Default::default()
                    },
                ));
            }
            let styled =
                StyledText::new(row.clone()).with_highlights(layered(tokens, &marks, &theme));
            let click = {
                let this = this.clone();
                let names = names.clone();
                move |which: usize, _: &mut Window, app: &mut App| {
                    let Some(word) = names.get(which).cloned() else {
                        return;
                    };
                    let _ = this.update(app, |forge, cx| {
                        let aimed_here = forge.editor.pointed.as_ref().is_some_and(|pointed| {
                            pointed.line == index + 1 && pointed.word == word
                        });
                        if aimed_here {
                            forge.follow(cx);
                        }
                    });
                }
            };
            let hover = {
                let this = this.clone();
                let names = names.clone();
                let opened = opened.clone();
                move |at: Option<usize>,
                      event: view::MouseMoveEvent,
                      _: &mut Window,
                      app: &mut App| {
                    let word =
                        at.and_then(|at| names.iter().find(|word| word.contains(&at)).cloned());
                    let pointed = word
                        .filter(|_| event.modifiers.control || event.modifiers.platform)
                        .map(|word| Pointed {
                            line: index + 1,
                            word,
                            at: (event.position.x.into(), event.position.y.into()),
                        });
                    let _ = this.update(app, |forge, cx| {
                        let elsewhere = forge
                            .editor
                            .pointed
                            .as_ref()
                            .is_some_and(|was| was.line != index + 1);
                        let this_line_moves = pointed.is_some() || !elsewhere;
                        if this_line_moves {
                            forge.aim(pointed, &opened, cx);
                        }
                    });
                }
            };
            let marked_here =
                marked.is_some_and(|(first, last)| (first..=last).contains(&(index + 1)));
            let lit = target == Some(index + 1) || marked_here;
            div()
                .id(id(format!("forge-blob-line-{}", index + 1)))
                .flex()
                .gap_3()
                .when(lit, |row| row.bg(theme.accent_soft))
                .child(
                    div()
                        .id(id(format!("forge-blob-number-{}", index + 1)))
                        .w(gutter)
                        .flex_none()
                        .role(Role::ListMarker)
                        .pr_2()
                        .flex()
                        .justify_end()
                        .border_r_1()
                        .border_color(theme.border)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::SECONDARY)
                        .text_color(theme.faint)
                        .child((index + 1).to_string()),
                )
                .child(
                    div()
                        .id(id(format!("forge-blob-text-{}", index + 1)))
                        .flex_1()
                        .min_w(px(0.))
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::SECONDARY)
                        .text_color(theme.foreground)
                        .whitespace_nowrap()
                        .child(
                            InteractiveText::new(
                                id(format!("forge-blob-code-{}", index + 1)),
                                styled,
                            )
                            .on_click(names.clone(), click)
                            .on_hover(hover),
                        ),
                )
                .into_any_element()
        },
    );
    div()
        .id(id("forge-code-lines"))
        .role(Role::Document)
        .aria_label(path_text(path))
        .focusable()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(list)
        .into_any_element()
}

pub(crate) fn card(forge: &Forge, theme: &Theme) -> Option<AnyElement> {
    let pointed = forge.editor.pointed.as_ref()?;
    let (name, found) = forge.aimed()?;
    let (signature, doc, caption) = match &found {
        Found::Asking => (name.clone(), None, format!("Looking up {name}…")),
        Found::Failed(why) => (
            name.clone(),
            None,
            format!("Could not look {name} up: {why}"),
        ),
        Found::Defined(found) if found.is_empty() => (
            name.clone(),
            None,
            "No definition in this repository".to_owned(),
        ),
        Found::Defined(found) => {
            let first = &found[0];
            let caption = match found.len() {
                1 => format!("{}:{} · Click to open", path_text(&first.path), first.line),
                many => format!("{many} definitions · Click to choose"),
            };
            (first.signature.clone(), first.doc.clone(), caption)
        }
    };
    let frame = div()
        .id(id("forge-definition-card"))
        .w(CARD_W)
        .flex()
        .flex_col()
        .gap(space::XXS)
        .px(space::SM)
        .py(space::XS)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .shadow_lg()
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .text_color(theme.foreground)
                .child(signature),
        )
        .children(doc.map(|doc| {
            div()
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(doc)
        }))
        .child(
            div()
                .pt(space::XXS)
                .text_size(design::text::CAPTION)
                .text_color(theme.faint)
                .child(caption),
        );
    let (x, y) = pointed.at;
    Some(
        view::anchored()
            .position_mode(AnchoredPositionMode::Window)
            .position(Point {
                x: px(x),
                y: px(y + 14.),
            })
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame)
            .into_any_element(),
    )
}

pub(crate) fn choices(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme) -> Option<AnyElement> {
    let choices = forge.editor.choices.as_ref()?;
    let rows: Vec<AnyElement> = choices
        .definitions
        .iter()
        .enumerate()
        .map(|(index, definition)| choice(index, definition, cx, theme))
        .collect();
    let targets: Vec<(Vec<u8>, String, usize)> = choices
        .definitions
        .iter()
        .map(|definition| {
            (
                definition.path.clone(),
                definition.oid.clone(),
                definition.line,
            )
        })
        .collect();
    let frame = design::composite(
        id("forge-definitions"),
        Role::Menu,
        format!("Definitions of {}", choices.name),
    )
    .active(0, targets.len())
    .on_press(cx.processor(move |forge, index: usize, _, cx| {
        if let Some((path, oid, line)) = targets.get(index).cloned() {
            forge.jump(path, oid, line, cx);
        }
    }))
    .build()
    .w(CARD_W)
    .flex()
    .flex_col()
    .py(space::XXS)
    .border_1()
    .border_color(theme.border_strong)
    .bg(theme.background)
    .shadow_lg()
    .occlude()
    .child(
        div()
            .px(space::SM)
            .py(space::XXS)
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
            .child(format!(
                "{} definitions of {}",
                choices.definitions.len(),
                choices.name
            )),
    )
    .children(rows);
    let (x, y) = choices.at;
    Some(
        view::anchored()
            .position_mode(AnchoredPositionMode::Window)
            .position(Point {
                x: px(x),
                y: px(y + 14.),
            })
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame)
            .into_any_element(),
    )
}

fn choice(
    index: usize,
    definition: &Definition,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let (path, oid, line) = (
        definition.path.clone(),
        definition.oid.clone(),
        definition.line,
    );
    let pick = cx.listener(move |forge, _: &ClickEvent, _, cx| {
        forge.jump(path.clone(), oid.clone(), line, cx)
    });
    let row = div()
        .id(id(format!("forge-definition-{index}")))
        .flex()
        .flex_col()
        .px(space::SM)
        .py(space::XXS)
        .cursor_pointer()
        .hover(|row| row.bg(theme.surface_raised))
        .on_click(pick)
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .text_color(theme.foreground)
                .truncate()
                .child(definition.signature.clone()),
        )
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.faint)
                .child(format!(
                    "{}:{}",
                    path_text(&definition.path),
                    definition.line
                )),
        );
    design::item(row, Role::MenuItem, index == 0).into_any_element()
}

pub(crate) fn outline(
    forge: &Forge,
    items: &[Item],
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let Some((path, oid)) = forge.nav().blob.clone() else {
        return div().into_any_element();
    };
    let line = forge.editor.line.unwrap_or(0) as u64;
    let at = items
        .iter()
        .rposition(|item| item.first <= line && line <= item.last);
    let rows: Vec<AnyElement> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let depth = item.name.matches("::").count();
            let shown = match item.kind {
                symbols::Kind::Impl => item.name.trim_start_matches("impl ").to_owned(),
                _ => item
                    .name
                    .rsplit("::")
                    .next()
                    .unwrap_or(&item.name)
                    .to_owned(),
            };
            let (path, oid, to) = (path.clone(), oid.clone(), item.keyword_line as usize);
            let open = cx.listener(move |forge, _: &ClickEvent, _, cx| {
                forge.jump(path.clone(), oid.clone(), to, cx)
            });
            let chosen = at == Some(index);
            let row = div()
                .id(id(format!("forge-outline-{index}")))
                .flex()
                .items_center()
                .gap(space::XS)
                .pl(design::rem(12. + 14. * depth as f64))
                .pr(space::SM)
                .h(design::size::ROW)
                .cursor_pointer()
                .text_size(design::text::SECONDARY)
                .when(chosen, |row| {
                    row.bg(theme.accent_soft)
                        .text_color(theme.accent_foreground)
                })
                .when(!chosen, |row| row.hover(|row| row.bg(theme.surface_raised)))
                .on_click(open)
                .child(
                    div()
                        .w(design::rem(40.))
                        .flex_none()
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::CAPTION)
                        .text_color(theme.faint)
                        .child(item.kind.keyword().trim_end_matches("_rules!")),
                )
                .child(div().min_w(px(0.)).truncate().child(shown));
            design::item(row.aria_selected(chosen), Role::ListBoxOption, chosen).into_any_element()
        })
        .collect();
    let body = match rows.is_empty() {
        true => div()
            .px(space::SM)
            .child(quiet("No items in this file", theme))
            .into_any_element(),
        false => {
            let targets: Vec<usize> = items
                .iter()
                .map(|item| item.keyword_line as usize)
                .collect();
            design::composite(id("forge-outline-rows"), Role::ListBox, "Outline")
                .active(at.unwrap_or_default(), items.len())
                .on_press(cx.processor(move |forge, index: usize, _, cx| {
                    if let Some(line) = targets.get(index) {
                        forge.jump(path.clone(), oid.clone(), *line, cx);
                    }
                }))
                .build()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .children(rows)
                .into_any_element()
        }
    };
    div()
        .id(id("forge-outline"))
        .w(OUTLINE_W)
        .flex_none()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(space::SM)
                .py(space::XS)
                .text_size(design::text::CAPTION)
                .font_weight(view::FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child("OUTLINE")
                .child(items.len().to_string()),
        )
        .child(body)
        .into_any_element()
}

pub(crate) fn edit_area(field: &TextField, theme: &Theme) -> AnyElement {
    div()
        .id(id("forge-edit"))
        .flex_1()
        .min_h(px(0.))
        .flex()
        .p(space::SM)
        .child(
            view::Textarea::new(id("forge-edit-text"), field, "The file's text")
                .size_full()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .text_color(theme.foreground),
        )
        .into_any_element()
}

pub(crate) fn commit_sheet(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<view::Sheet> {
    let form = forge.editor.commit.as_ref()?;
    let edit = forge.editor.edit.as_ref()?;
    let browsed = forge
        .nav()
        .rev
        .as_deref()
        .map(ref_label)
        .unwrap_or_else(|| "the head".to_owned());
    let picked = match form.destination {
        Destination::NewBranch => 0,
        Destination::Browsed => 1,
    };
    let pick = cx.listener(|forge, at: &usize, _, cx| {
        let destination = match at {
            0 => Destination::NewBranch,
            _ => Destination::Browsed,
        };
        forge.pick_destination(destination, cx)
    });
    let dismiss = cx.listener(|forge, _: &(), _, cx| forge.close_commit_form(cx));
    let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| forge.close_commit_form(cx));
    let commit = cx.listener(|forge, _: &ClickEvent, _, cx| forge.commit_edit(cx));
    let working = forge.editor.saving == Some(crate::editor::Saving::Working);
    let failed = match &forge.editor.saving {
        Some(crate::editor::Saving::Failed(said)) => Some(said.clone()),
        _ => None,
    };
    let verb = match form.destination {
        Destination::NewBranch => "Commit and open change",
        Destination::Browsed => "Commit",
    };
    let destination = match form.destination {
        Destination::NewBranch => design::field(
            view::Input::new(id("forge-commit-branch"), &form.branch, "Branch name"),
            ladder,
            theme,
        )
        .label("Branch")
        .mono()
        .caption(format!("A change from it into {browsed} opens for review."))
        .into_any_element(),
        Destination::Browsed => quiet(
            format!("The commit becomes the new head of {browsed}."),
            theme,
        ),
    };
    Some(
        design::sheet("forge-commit", "Commit changes", ladder, theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .w(px(460.))
                    .flex()
                    .flex_col()
                    .gap(space::LG)
                    .child(heading(
                        id("forge-commit-title"),
                        "Commit changes",
                        2,
                        theme,
                    ))
                    .child(
                        div()
                            .font_family(design::fonts::FAMILY_MONO)
                            .text_size(design::text::SECONDARY)
                            .text_color(theme.muted)
                            .child(path_text(&edit.path)),
                    )
                    .child(
                        design::field(
                            view::Input::new(
                                id("forge-commit-message"),
                                &form.message,
                                "Commit message",
                            ),
                            ladder,
                            theme,
                        )
                        .label("Message"),
                    )
                    .child(design::segmented(
                        id("forge-commit-to"),
                        "Where the commit goes",
                        ladder,
                        theme,
                        Some(picked),
                        [
                            (id("forge-commit-to-branch"), "New branch and change".into()),
                            (
                                id("forge-commit-to-head"),
                                format!("Commit to {browsed}").into(),
                            ),
                        ],
                        move |at, window, app| pick(&at, window, app),
                    ))
                    .child(destination)
                    .children(failed.map(|said| {
                        div()
                            .id(id("forge-commit-failed"))
                            .role(Role::Alert)
                            .text_size(design::text::SECONDARY)
                            .text_color(theme.danger)
                            .child(said)
                    }))
                    .child(design::form_verbs(
                        button(id("forge-commit-cancel"), "Cancel", ladder, theme, cancel)
                            .kind(Kind::Quiet),
                        button(id("forge-commit-go"), verb, ladder, theme, commit)
                            .kind(Kind::Primary)
                            .busy(working),
                    )),
            ),
    )
}
