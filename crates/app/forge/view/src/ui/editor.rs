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
use crate::editor::{Definition, Destination, Editor, Found, Pointed, Saving, found};
use crate::resolve::Opened;
use crate::turned::Turned;
use crate::ui::components::{button, copied, id, path_text, quiet, ref_label, short_hex};
use crate::words;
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
    let at = open
        .iter()
        .position(|tab| showing.as_deref() == Some(&tab.path[..]))
        .unwrap_or_default();
    let list = design::composite(id("forge-editor-tabs"), Role::TabList, say!(open_files))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, open.len())
        .on_move(cx.processor(|forge, index: usize, _, cx| forge.pick_tab(index, cx)))
        .on_press(
            cx.listener(|forge, press: &design::Press, _, cx| forge.pick_tab(press.index, cx)),
        );
    let items = list.items();
    let mut list = list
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
        let edited = forge.is_edited(&tab.path);
        let close = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.close_tab(index, cx));
        let label = design::tab(
            id(format!("forge-editor-tab-{index}")),
            name.clone(),
            selected,
            ladder,
            theme,
            items.click(index),
        )
        .h_full()
        .pl(space::MD)
        .pr(space::XXS)
        .text_type(design::text::SECONDARY)
        .font_weight(view::FontWeight::NORMAL)
        .when(!tab.pinned, |label| label.italic())
        .when(edited, |label| {
            label.aria_label(design::heard([name.clone(), say!(edited).to_owned()]))
        });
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
            .child(items.placed(index, label, Role::Tab))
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
                    design::icon("x", design::text::SECONDARY.size),
                    say!(close_name, name),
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
    let elsewhere = forge.edited_on(path).filter(|_| !editing);
    let edited_on = elsewhere.map(|rev| ref_label(&rev));
    let trail = forge.editor();
    let goes_back = (trail.as_ref()).is_some_and(|editor| !editor.back.is_empty());
    let goes_forward = trail.is_some_and(|editor| !editor.forward.is_empty());
    let back = cx.listener(|forge, _: &ClickEvent, _, cx| forge.step_trail(true, cx));
    let forward = cx.listener(|forge, _: &ClickEvent, _, cx| forge.step_trail(false, cx));
    let named = path_text(path);
    let named = design::value_to_copy("forge-blob-path", say!(path), named, ladder, theme);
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
                design::icon("arrow-left", design::text::BODY.size),
                say!(back),
                ladder,
                theme,
                back,
            )
            .enabled(goes_back),
        )
        .child(
            design::icon_button(
                id("forge-editor-forward"),
                design::icon("arrow-right", design::text::BODY.size),
                say!(forward),
                ladder,
                theme,
                forward,
            )
            .enabled(goes_forward),
        )
        .child(
            div()
                .id(id("forge-blob-title"))
                .role(Role::Heading)
                .aria_level(2)
                .min_w(px(0.))
                .ml(space::XS)
                .text_type(design::text::BODY)
                .text_color(theme.foreground)
                .child(copied(named, forge, cx)),
        )
        .child(quiet(short_hex(oid), theme))
        .child(div().flex_1());
    if editing {
        let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| {
            forge.cancel_edit(cx);
            forge.turns(Turned::Code, cx);
        });
        let commit = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_commit_form(cx));
        return bar
            .child(quiet(say!(editing), theme))
            .child(
                button(id("forge-edit-cancel"), say!(cancel), ladder, theme, cancel)
                    .kind(Kind::Quiet)
                    .small(),
            )
            .child(
                button(
                    id("forge-edit-commit"),
                    say!(commit_ellipsis),
                    ladder,
                    theme,
                    commit,
                )
                .kind(Kind::Primary)
                .small(),
            );
    }
    if let Some(rev) = edited_on {
        let cancel = cx.listener(|forge, _: &ClickEvent, _, cx| {
            forge.cancel_edit(cx);
            forge.turns(Turned::Code, cx);
        });
        return bar.child(quiet(say!(edited_on_rev, rev), theme)).child(
            button(
                id("forge-edit-cancel"),
                say!(discard_edit),
                ladder,
                theme,
                cancel,
            )
            .kind(Kind::Quiet)
            .small(),
        );
    }
    let find = cx.listener(|forge, _: &ClickEvent, window, cx| forge.find_in_file(window, cx));
    let outline = cx.listener(|forge, _: &ClickEvent, _, cx| forge.toggle_outline(cx));
    let edit = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.edit_file(cx);
        if forge.open_edit().is_some() {
            window.focus(id("forge-edit-text"));
        }
    });
    let is_text = forge.open_is_text();
    let bar = bar
        .child(design::icon_button(
            id("forge-editor-find"),
            design::icon("search", design::text::BODY.size),
            say!(find_in_file),
            ladder,
            theme,
            find,
        ))
        .child(
            design::icon_button(
                id("forge-editor-outline"),
                design::icon("list-tree", design::text::BODY.size),
                say!(outline),
                ladder,
                theme,
                outline,
            )
            .opened(forge.layout.outline)
            .when(forge.layout.outline, |toggle| {
                toggle.bg(theme.surface_raised).text_color(theme.foreground)
            }),
        );
    let takes_an_edit = is_text && forge.browses_a_branch() && !forge.only_reads();
    if !takes_an_edit {
        return bar;
    }
    bar.child(
        button(id("forge-editor-edit"), say!(edit), ladder, theme, edit)
            .kind(Kind::Outline)
            .small(),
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
    (oid, at): (&str, usize),
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let count = found_lines.len();
    let step = |forward: bool| {
        let lines = found_lines.clone();
        move |forge: &mut Forge, cx: &mut Context<Forge>| {
            forge.in_editor(cx, |editor, cx| editor.find_step(forward, &lines, cx));
        }
    };
    let (up_step, down_step, next_step) = (step(false), step(true), step(true));
    let up = cx.listener(move |forge, _: &ClickEvent, _, cx| up_step(forge, cx));
    let down = cx.listener(move |forge, _: &ClickEvent, _, cx| down_step(forge, cx));
    let next = cx.listener(move |forge, _: &(), _, cx| next_step(forge, cx));
    let leaves = |of: String, lines: Rc<Vec<usize>>| {
        move |forge: &mut Forge, cx: &mut Context<Forge>| {
            forge.in_editor(cx, |editor, cx| editor.leave_find(&of, &lines, cx));
            forge.turns(Turned::Code, cx);
        }
    };
    let escapes = leaves(oid.to_owned(), found_lines.clone());
    let escape = cx.listener(move |forge, event: &KeyDownEvent, _, cx| {
        if event.keystroke.key == "escape" {
            escapes(forge, cx);
        }
    });
    let closes = leaves(oid.to_owned(), found_lines);
    let close = cx.listener(move |forge, _: &ClickEvent, _, cx| closes(forge, cx));
    let said = match (count, field.is_blank()) {
        (_, true) => String::new(),
        (0, false) => say!(no_results).to_owned(),
        (count, false) => words::found_at(at, count),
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
                    view::Input::new(id("forge-find-field"), field, say!(find_in_file))
                        .placeholder(say!(find_in_file))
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
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(said),
        )
        .child(
            design::icon_button(
                id("forge-find-previous"),
                design::icon("chevron-up", design::text::BODY.size),
                say!(previous_match),
                ladder,
                theme,
                up,
            )
            .enabled(count > 0),
        )
        .child(
            design::icon_button(
                id("forge-find-next"),
                design::icon("chevron-down", design::text::BODY.size),
                say!(next_match),
                ladder,
                theme,
                down,
            )
            .enabled(count > 0),
        )
        .child(div().flex_1())
        .child(design::icon_button(
            id("forge-find-close"),
            design::icon("x", design::text::BODY.size),
            say!(close_find),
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

fn layered(marks: &[(Range<usize>, HighlightStyle)]) -> Vec<(Range<usize>, HighlightStyle)> {
    let spans: Vec<(Range<usize>, HighlightStyle)> = marks.to_vec();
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
    reason = "the open file's lines, items, names and name ride beside the theme into the list's painter"
)]
pub(crate) fn code(
    forge: &Forge,
    path: &[u8],
    oid: &str,
    lines: Rc<Lines>,
    items: Rc<Vec<Item>>,
    named: Rc<Vec<Vec<Range<usize>>>>,
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let count = lines.rows.len();
    let digit = design::type_scale::Step::Secondary.pointer().size as f32 * MONO_DIGIT_EM;
    let gutter = design::rem(f64::from(count.to_string().len() as f32 * digit)) + space::BLOCK;
    let name = path_text(path);
    let key = format!("{oid}:{name}");
    let source = (forge.code_sources).source(&key, &name, || lines.rows.join("\n"));
    let Some(editor) = forge.editor() else {
        return div().into_any_element();
    };
    let wanted = (editor.find.as_ref())
        .map(TextField::text)
        .unwrap_or_default();
    let matches = Rc::new(found(&lines.rows, &wanted));
    let current = (!matches.is_empty()).then(|| editor.found_at % matches.len());
    let pointed = editor.pointed.clone();
    let target = editor.line;
    let marked = forge.marked_lines(path);
    let this = cx.weak_entity();
    let opened = Rc::new(Opened {
        path: Rc::from(path),
        oid: Rc::from(oid),
        lines: lines.clone(),
        items,
    });
    let theme = *theme;
    let at = editor.stands_in(oid).clamp(1, count.max(1)) - 1;
    let names_there = named.get(at).cloned().unwrap_or_default();
    let (stands, looks_up) = (oid.to_owned(), opened.clone());
    let left = forge.layout.tree + forge.layout.files;
    let grid = design::composite(id("forge-code-lines"), Role::Grid, path_text(path))
        .active(at, count)
        .cells(editor.name_on(at + 1, &names_there))
        .track_scroll(&editor.scroll)
        .on_move(cx.processor(move |forge, index: usize, _, cx| {
            forge.in_editor(cx, |editor, cx| editor.stand(&stands, index + 1, cx));
        }))
        .on_move_cell(
            cx.processor(move |forge, step: design::CellStep, window, cx| {
                let foot = (left, f32::from(window.viewport_size().height));
                let browsed = forge.head_oid();
                forge.in_editor(cx, |editor, cx| {
                    editor.step_name(step, &names_there, &looks_up, browsed, foot, cx);
                });
            }),
        )
        .on_press(cx.listener(|forge, _: &design::Press, _, cx| {
            forge.turns(Turned::Code, cx);
            forge.in_editor(cx, Editor::follow);
        }));
    let list = crate::ui::components::rows(
        "forge-blob-lines",
        count,
        Some(lines.widest),
        Some(&editor.scroll),
        move |index| {
            let row = &lines.rows[index];
            let names: Vec<Range<usize>> = named.get(index).cloned().unwrap_or_default();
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
            let styled = StyledText::new(row.clone()).with_highlights(layered(&marks));
            let styled = match source {
                Some(source) => styled.code_line(source, index as u32),
                None => styled,
            };
            let click = {
                let this = this.clone();
                let names = names.clone();
                move |which: usize, _: &mut Window, app: &mut App| {
                    let Some(word) = names.get(which).cloned() else {
                        return;
                    };
                    let follow = |editor: &mut Editor, cx: &mut Context<Editor>| {
                        let aimed_here = editor.pointed.as_ref().is_some_and(|pointed| {
                            pointed.line == index + 1 && pointed.word == word
                        });
                        if aimed_here {
                            editor.follow(cx);
                        }
                    };
                    let _ = this.update(app, |forge, cx| {
                        forge.turns(Turned::Code, cx);
                        forge.in_editor(cx, follow);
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
                        let browsed = forge.head_oid();
                        forge.in_editor(cx, |editor, cx| {
                            let was = editor.pointed.as_ref();
                            let elsewhere = was.is_some_and(|was| was.line != index + 1);
                            let this_line_moves = pointed.is_some() || !elsewhere;
                            if this_line_moves {
                                editor.aim(pointed, &opened, browsed, cx);
                            }
                        });
                    });
                }
            };
            let marked_here =
                marked.is_some_and(|(first, last)| (first..=last).contains(&(index + 1)));
            let lit = target == Some(index + 1) || marked_here;
            let cell = div()
                .id(id(format!("forge-blob-cell-{}", index + 1)))
                .flex_1()
                .min_w(px(0.))
                .flex()
                .gap(space::MD)
                .aria_label(words::code_line(index as u64 + 1, row))
                .child(
                    div()
                        .id(id(format!("forge-blob-number-{}", index + 1)))
                        .w(gutter)
                        .flex_none()
                        .pr(space::SM)
                        .flex()
                        .justify_end()
                        .border_r_1()
                        .border_color(theme.border)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted)
                        .child((index + 1).to_string()),
                )
                .child(
                    div()
                        .id(id(format!("forge-blob-text-{}", index + 1)))
                        .flex_1()
                        .min_w(px(0.))
                        .pr(space::BLOCK)
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_type(design::text::SECONDARY)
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
                );
            div()
                .id(id(format!("forge-blob-line-{}", index + 1)))
                .flex()
                .when(lit, |row| row.bg(theme.accent_soft))
                .role(Role::Row)
                .child(design::item(cell, Role::GridCell, index == at))
                .into_any_element()
        },
    );
    grid.build()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(crate::list::lines_of(&name, list, forge))
        .into_any_element()
}

/// What is known of the name pointed at: its signature, what is written on it, and where it is
/// defined with what a press there does.
struct Known {
    signature: String,
    doc: Option<String>,
    stands: String,
    presses: Option<&'static str>,
}

fn known(name: &str, found: &Found) -> Known {
    let unsaid = |stands: String| Known {
        signature: name.to_owned(),
        doc: None,
        stands,
        presses: None,
    };
    match found {
        Found::Asking => unsaid(say!(looking_up_name, name)),
        Found::Failed(why) => unsaid(say!(could_not_look_name_up, name, why)),
        Found::Defined(found) => match found.as_slice() {
            [] => unsaid(say!(no_definition_in_this_repository).to_owned()),
            [first, more @ ..] => Known {
                signature: first.signature.clone(),
                doc: first.doc.clone(),
                stands: match more.len() {
                    0 => format!("{}:{}", path_text(&first.path), first.line),
                    more => say!(more_definitions, more = more + 1),
                },
                presses: Some(match more.is_empty() {
                    true => say!(click_to_open),
                    false => say!(click_to_choose),
                }),
            },
        },
    }
}

pub(crate) fn tells(forge: &Forge, lines: &[String]) -> Option<design::Said> {
    let editor = forge.editor()?;
    if let Some((name, found)) = editor.aimed() {
        let known = known(&name, &found);
        let said = match found {
            Found::Asking => vec![name],
            _ => (std::iter::once(known.signature))
                .chain(known.doc)
                .chain([known.stands])
                .collect(),
        };
        return Some(design::Said::polite(design::heard(said)));
    }
    let wanted = editor.find.as_ref().filter(|field| !field.is_blank())?;
    let matches = found(lines, &wanted.text());
    let said = match matches.len() {
        0 => say!(no_results).to_owned(),
        count => {
            let line = matches[editor.found_at % count].0;
            let text = words::code_line(line as u64 + 1, &lines[line]);
            design::heard([words::found_at(editor.found_at, count), text])
        }
    };
    Some(design::Said::polite(said))
}

pub(crate) fn card(forge: &Forge, theme: &Theme) -> Option<AnyElement> {
    let editor = forge.editor()?;
    let pointed = editor.pointed.as_ref()?;
    let (name, found) = editor.aimed()?;
    let Known {
        signature,
        doc,
        stands,
        presses,
    } = known(&name, &found);
    let caption = match presses {
        Some(presses) => format!("{stands} · {presses}"),
        None => stands,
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
                .text_type(design::text::SECONDARY)
                .text_color(theme.foreground)
                .child(signature),
        )
        .children(doc.map(|doc| {
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(doc)
        }))
        .child(
            match found {
                Found::Asking => design::reading("found-caption", caption, theme),
                _ => div()
                    .id("found-caption")
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(caption),
            }
            .pt(space::XXS),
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
    let editor = forge.editor()?;
    let choices = editor.choices.as_ref()?;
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
    let active = choices.active;
    let moves = || {
        cx.processor(|forge, index: usize, _, cx| {
            forge.in_editor(cx, |editor, cx| editor.choice_at(index, cx))
        })
    };
    let menu = design::composite(
        id(DEFINITIONS),
        Role::Menu,
        say!(definitions_of_name, name = choices.name),
    )
    .active(active, targets.len())
    .on_move(moves())
    .on_hand(moves())
    .on_press(cx.listener(move |forge, press: &design::Press, _, cx| {
        if let Some((path, oid, line)) = targets.get(press.index).cloned() {
            forge.jump(path, oid, line, cx);
        }
    }));
    let made = menu.items();
    let rows: Vec<AnyElement> = choices
        .definitions
        .iter()
        .enumerate()
        .map(|(index, definition)| choice(index, definition, index == active, &made, theme))
        .collect();
    let frame = menu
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
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(say!(
                    definitions_definitions_of_name,
                    definitions = choices.definitions.len(),
                    name = choices.name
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

const DEFINITIONS: &str = "forge-definitions";

fn choice(
    index: usize,
    definition: &Definition,
    active: bool,
    made: &design::Items,
    theme: &Theme,
) -> AnyElement {
    let row = div()
        .id(id(format!("forge-definition-{index}")))
        .flex()
        .flex_col()
        .px(space::SM)
        .py(space::XXS)
        .when(active, |row| row.bg(theme.surface_raised))
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .text_color(theme.foreground)
                .truncate()
                .child(definition.signature.clone()),
        )
        .child(
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(format!(
                    "{}:{}",
                    path_text(&definition.path),
                    definition.line
                )),
        );
    made.item(index, row, Role::MenuItem).into_any_element()
}

const OUTLINE: &str = "forge-outline-rows";

pub(crate) fn outline(
    forge: &Forge,
    items: &[Item],
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> AnyElement {
    let Some((path, oid)) = forge.nav().blob.clone() else {
        return div().into_any_element();
    };
    let line = (forge.editor()).and_then(|editor| editor.line);
    let line = line.unwrap_or(0) as u64;
    let at = items
        .iter()
        .rposition(|item| item.first <= line && line <= item.last);
    let walked = crate::ui::components::walked(forge, OUTLINE);
    let on = match walked {
        true => crate::ui::components::cursor(forge, OUTLINE).0,
        false => at.unwrap_or_default(),
    };
    let targets: Vec<usize> = items
        .iter()
        .map(|item| item.keyword_line as usize)
        .collect();
    let list = design::composite(id(OUTLINE), Role::ListBox, say!(outline))
        .active(on.min(items.len().saturating_sub(1)), items.len())
        .on_move(cx.processor(|forge, index: usize, _, cx| {
            forge.on_page.list_cursor = Some((OUTLINE, index, 0));
            cx.notify();
        }))
        .on_press(cx.listener(move |forge, press: &design::Press, _, cx| {
            if let Some(line) = targets.get(press.index) {
                forge.jump(path.clone(), oid.clone(), *line, cx);
                forge.turns(Turned::Code, cx);
            }
        }));
    let made = list.items();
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
            let chosen = at == Some(index);
            let row = div()
                .id(id(format!("forge-outline-{index}")))
                .flex()
                .items_center()
                .gap(space::XS)
                .pl(design::rem(12. + 14. * depth as f64))
                .pr(space::SM)
                .h(design::size::ROW)
                .text_type(design::text::SECONDARY)
                .when(chosen, |row| {
                    row.bg(theme.accent_soft)
                        .text_color(theme.accent_foreground)
                })
                .when(!chosen, |row| row.hover(|row| row.bg(theme.surface_raised)))
                .when(walked && index == on && !chosen, |row| {
                    row.bg(theme.surface_raised)
                })
                .aria_label(design::heard([
                    format!("{} {}", item.kind.keyword(), item.name),
                    say!(line_keyword_line, keyword_line = item.keyword_line),
                ]))
                .child(
                    div()
                        .w(design::rem(40.))
                        .flex_none()
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted)
                        .child(item.kind.keyword().trim_end_matches("_rules!")),
                )
                .child(div().min_w(px(0.)).truncate().child(shown));
            made.item(index, row.aria_selected(chosen), Role::ListBoxOption)
                .into_any_element()
        })
        .collect();
    let body = match rows.is_empty() {
        true => div()
            .px(space::SM)
            .child(quiet(say!(no_items_in_this_file), theme))
            .into_any_element(),
        false => list
            .build()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .children(rows)
            .into_any_element(),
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
                .text_type(design::text::SECONDARY)
                .font_weight(view::FontWeight::MEDIUM)
                .text_color(theme.muted)
                .child("OUTLINE")
                .child(items.len().to_string()),
        )
        .child(body)
        .into_any_element()
}

pub(crate) fn edit_area(field: &TextField, name: &str, theme: &Theme) -> AnyElement {
    div()
        .id(id("forge-edit"))
        .flex_1()
        .min_h(px(0.))
        .flex()
        .p(space::SM)
        .child(
            view::Textarea::new(id("forge-edit-text"), field, say!(files_text))
                .language(name)
                .size_full()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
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
    let edit = forge.open_edit()?;
    let form = edit.commit.as_ref()?;
    let browsed = forge
        .nav()
        .rev
        .as_deref()
        .map(ref_label)
        .unwrap_or_else(|| say!(head).to_owned());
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
    let working = form.saving == Some(Saving::Working);
    let failed = match &form.saving {
        Some(Saving::Failed(said)) => Some(said.clone()),
        _ => None,
    };
    let verb = match form.destination {
        Destination::NewBranch => say!(commit_and_open_change),
        Destination::Browsed => say!(commit),
    };
    let destination = match form.destination {
        Destination::NewBranch => design::field(
            view::Input::new(id("forge-commit-branch"), &form.branch, say!(branch_name)),
            ladder,
            theme,
        )
        .label(say!(branch))
        .mono()
        .caption(say!(change_from_it_into_browsed, browsed))
        .into_any_element(),
        Destination::Browsed => quiet(say!(commit_becomes_new_head_of, browsed), theme),
    };
    Some(
        design::sheet("forge-commit", say!(commit_changes), ladder, theme)
            .on_dismiss(dismiss)
            .child(design::sheet_title(
                id("forge-commit-head"),
                say!(commit_changes),
                ladder,
                theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::LG)
                    .p(space::BLOCK)
                    .child(
                        div()
                            .font_family(design::fonts::FAMILY_MONO)
                            .text_type(design::text::SECONDARY)
                            .text_color(theme.muted)
                            .child(path_text(&edit.path)),
                    )
                    .child(
                        design::field(
                            view::Input::new(
                                id("forge-commit-message"),
                                &form.message,
                                say!(commit_message),
                            ),
                            ladder,
                            theme,
                        )
                        .label(say!(message)),
                    )
                    .child(design::segmented(
                        id("forge-commit-to"),
                        say!(where_commit_goes),
                        ladder,
                        theme,
                        Some(picked),
                        [
                            (
                                id("forge-commit-to-branch"),
                                say!(new_branch_and_change).into(),
                            ),
                            (
                                id("forge-commit-to-head"),
                                say!(commit_to_browsed, browsed).into(),
                            ),
                        ],
                        move |at, window, app| pick(&at, window, app),
                    ))
                    .child(destination)
                    .children(failed.map(|said| {
                        div()
                            .id(id("forge-commit-failed"))
                            .role(Role::Alert)
                            .aria_live(view::accesskit::Live::Assertive)
                            .text_type(design::text::SECONDARY)
                            .text_color(theme.danger)
                            .child(said)
                    }))
                    .child(design::form_verbs(
                        button(
                            id("forge-commit-cancel"),
                            say!(cancel),
                            ladder,
                            theme,
                            cancel,
                        )
                        .kind(Kind::Quiet),
                        button(id("forge-commit-go"), verb, ladder, theme, commit)
                            .kind(Kind::Primary)
                            .busy(working),
                    )),
            ),
    )
}
