//! A page's blocks as the editor draws them, under a pointer and a finger: each block's field
//! styled by its kind, what leads it (a bullet, a number, a box, a chevron), its comments' pin,
//! who else is in it, its mark when changed since a version, its menu and its words' toolbar.
use std::sync::Arc;

use view::design::{self, space};
use view::prelude::*;
use view::wire::{Edge, Mark};
use view::{Div, FontWeight, Stateful, Textarea};

use crate::doc::{Row, cell_id, field_id};
use crate::edit::Choice;
use crate::md::Kind;
use crate::{Cx, Kit, MenuKind, Pages, words};

pub(crate) fn paper(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let Some(doc) = &view.doc else {
        return div().id("pages-paper");
    };
    let counts = counts(view);
    let mut column = div()
        .id("pages-paper")
        .focusable()
        .w_full()
        .max_w(rem(720.))
        .mx_auto()
        .px(match k.ladder.touch {
            true => space::BLOCK,
            false => space::XL,
        })
        .py(space::XL)
        .flex()
        .flex_col()
        .gap(space::XS);
    for row in &doc.rows {
        column = column.child(block(view, row, 0, &counts, cx, k));
    }
    let end =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.end_of_page(window, cx));
    column = column.child(
        div()
            .id("pages-end")
            .w_full()
            .h(rem(120.))
            .cursor_text()
            .on_click(end),
    );
    let keys = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        selection_key(view, event, window, cx)
    });
    column.on_key_down(keys)
}

fn rem(px: f64) -> view::Rems {
    design::rem(px)
}

fn counts(view: &Pages) -> std::collections::BTreeMap<u64, usize> {
    let threads = view.talk.threads.ready().cloned().unwrap_or_default();
    let mut counts = std::collections::BTreeMap::new();
    for threaded in threads.iter().filter(|threaded| !threaded.thread.resolved) {
        *counts.entry(threaded.thread.block).or_insert(0) += threaded.thread.notes as usize;
    }
    counts
}

fn selection_key(view: &mut Pages, event: &KeyDownEvent, window: &mut Window, cx: Cx) {
    if view.selected.is_empty() {
        return;
    }
    let key = event.keystroke.key.as_str();
    let command = event.keystroke.modifiers.platform | event.keystroke.modifiers.control;
    let shift = event.keystroke.modifiers.shift;
    match (key, command, shift) {
        ("c", true, _) => view.copy_selected(cx),
        ("backspace" | "delete", false, _) => view.delete_selected(window, cx),
        ("up", true, true) => view.move_selected(false, cx),
        ("down", true, true) => view.move_selected(true, cx),
        ("up", false, true) => view.select_more(false, cx),
        ("down", false, true) => view.select_more(true, cx),
        ("escape", _, _) => {
            view.selected.clear();
            cx.notify();
        }
        _ => {}
    }
}

fn block(
    view: &Pages,
    row: &Row,
    depth: usize,
    counts: &std::collections::BTreeMap<u64, usize>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let id = row.id;
    let theme = k.theme;
    let selected = view.selected.contains(&id);
    let indent = row.block.kind.indent() as usize + depth;
    let mut line = div()
        .id(ElementId::Name(format!("pages-row-{id}").into()))
        .relative()
        .flex()
        .items_start()
        .gap(space::SM)
        .pl(rem(24. * indent as f64))
        .rounded_sm()
        .when(selected, |line| line.bg(theme.accent_soft));
    if let Some(lead) = lead(view, row, cx, k) {
        line = line.child(lead);
    }
    let words = body(view, row, cx, k);
    line = match todo_drop(&row.block.kind, &k.ladder) {
        Some(drop) => line.child(div().flex_1().min_w_0().pt(drop).child(words)),
        None => line.child(words),
    };
    let count = counts.get(&id).copied().unwrap_or(0);
    let offers_a_comment = (view.focus == Some(id)) & !k.ladder.touch;
    if (count > 0) | offers_a_comment {
        let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.open_comments(id, window, cx)
        });
        line = line.child(
            div()
                .id(ElementId::Name(format!("pages-row-{id}-comments").into()))
                .flex_none()
                .cursor_pointer()
                .on_click(open)
                .aria_label(words::COMMENTS)
                .flex()
                .items_center()
                .gap(space::XXS)
                .text_color(theme.muted)
                .child(design::icon("message-square", k.ladder.icon_row))
                .when(count > 0, |gutter| gutter.child(words::count(count))),
        );
    }
    let someone_else = view.editor_of(id).filter(|by| Some(*by) != view.me);
    if let Some(by) = someone_else {
        let name = view
            .names
            .get(&by)
            .cloned()
            .unwrap_or_else(|| by.to_string());
        line = line.child(
            div()
                .id(ElementId::Name(format!("pages-row-{id}-editing").into()))
                .flex_none()
                .aria_label(words::editing(&name))
                .child(design::avatar(&name, k.ladder.avatar, &theme)),
        );
    }
    let talking = (view.talk.on == Some(id)) & !k.ladder.touch;
    if talking {
        line = line.child(super::talk::popover(view, id, cx, k));
    }
    if let Some(by) = view.history.changed.get(&id).copied() {
        let name = by
            .and_then(|by| view.names.get(&by).cloned())
            .unwrap_or_default();
        line = line
            .border_l_2()
            .border_color(theme.accent)
            .child(design::avatar(&name, k.ladder.avatar, &theme).flex_none());
    }
    if view.reveal.is_some_and(|(row, _)| row == id) {
        let (_, n) = view.reveal.unwrap_or_default();
        line = line.child(
            div()
                .id(ElementId::Name(format!("pages-reveal-{n}").into()))
                .absolute()
                .inset_0()
                .aria_active_descendant(),
        );
    }
    let focused = view.focus == Some(id);
    let has_words = !row.field.selection().is_empty();
    if focused & has_words & !k.ladder.touch & view.menu.is_none() {
        line = line.child(toolbar(cx, k));
    }
    if view.menu.as_ref().is_some_and(|menu| menu.row == id) {
        line = line.child(menu(view, cx, k));
    }
    let link = view.link_under.as_ref().filter(|(row, _)| *row == id);
    if let Some((_, url)) = link.filter(|_| focused & !has_words & view.menu.is_none()) {
        let shown = crate::edit::link_target(url)
            .and_then(|target| view.title_of(target.page()))
            .unwrap_or_else(|| url.clone());
        let url = url.clone();
        let follow = cx
            .listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.follow(url.clone(), cx));
        line = line.child(
            div()
                .id("pages-link-chip")
                .absolute()
                .bottom_full()
                .left_0()
                .mb(space::XS)
                .px(space::SM)
                .py(space::XXS)
                .flex()
                .items_center()
                .gap(space::XS)
                .bg(theme.surface_raised)
                .border_1()
                .border_color(theme.border)
                .rounded_md()
                .shadow_md()
                .cursor_pointer()
                .on_click(follow)
                .aria_label(words::OPEN_PAGE)
                .child(design::icon("arrow-up-right", k.ladder.icon_row).text_color(theme.link))
                .child(div().text_color(theme.link).child(shown)),
        );
    }
    let open = matches!(row.block.kind, Kind::Toggle { open: true });
    match open & !row.children.is_empty() {
        true => div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(line)
            .children(
                row.children
                    .iter()
                    .map(|child| block(view, child, depth + 1, counts, cx, k)),
            )
            .into_any_element(),
        false => line.into_any_element(),
    }
}

fn lead(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let id = row.id;
    let theme = k.theme;
    let mark = |text: String| {
        div()
            .flex_none()
            .min_w(rem(18.))
            .text_color(theme.muted)
            .child(text)
            .into_any_element()
    };
    match &row.block.kind {
        Kind::Bullet { .. } => Some(mark("•".into())),
        Kind::Numbered { number, .. } => Some(mark(format!("{number}."))),
        Kind::Todo { done, .. } => {
            let check =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.check(id, cx));
            Some(
                design::tick_box(
                    ElementId::Name(format!("pages-check-{id}").into()),
                    words::TODO,
                    *done,
                    true,
                    &k.ladder,
                    &theme,
                    check,
                )
                .flex_none()
                .into_any_element(),
            )
        }
        Kind::Toggle { open } => {
            let toggle =
                cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.toggle(id, cx));
            let glyph = match open {
                true => "chevron-down",
                false => "chevron-right",
            };
            Some(
                design::icon_button(
                    ElementId::Name(format!("pages-toggle-{id}").into()),
                    design::icon(glyph, k.ladder.icon_row),
                    words::BLOCKS,
                    &k.ladder,
                    &theme,
                    toggle,
                )
                .into_any_element(),
            )
        }
        Kind::Callout(kind) => {
            let glyph = match kind.as_str() {
                "WARNING" | "CAUTION" => "triangle-alert",
                "TIP" => "lightbulb",
                "IMPORTANT" => "circle-alert",
                _ => "info",
            };
            Some(
                design::icon(glyph, k.ladder.icon_row)
                    .flex_none()
                    .text_color(theme.muted)
                    .into_any_element(),
            )
        }
        _ => {
            let _ = view;
            None
        }
    }
}

fn body(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    match &row.block.kind {
        Kind::Divider => div()
            .flex_1()
            .my(space::SM)
            .h(px(1.))
            .bg(theme.border)
            .into_any_element(),
        Kind::Table { .. } => table(row, cx, k),
        Kind::Image { url } => picture(view, row, url, k),
        kind => {
            let area = field(view, row, cx, k);
            let area = match kind_type(kind, &k.ladder) {
                Some(role) => area.text_type(role),
                None => area,
            };
            let styled = match kind {
                Kind::Title => area.font_weight(FontWeight::BOLD),
                Kind::Heading(_) => area.font_weight(FontWeight::SEMIBOLD),
                Kind::Code { .. } | Kind::Raw => area
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::MONO),
                Kind::Todo { done: true, .. } => area.text_color(theme.muted).line_through(),
                _ => area,
            };
            let boxed = div().flex_1().min_w_0().child(styled.w_full());
            match kind {
                Kind::Quote => boxed
                    .border_l_2()
                    .border_color(theme.border_strong)
                    .pl(space::MD),
                Kind::Callout(_) => boxed.bg(theme.surface).p(space::MD).rounded_md(),
                Kind::Code { lang } => boxed.bg(theme.surface).p(space::MD).rounded_md().when(
                    !lang.is_empty(),
                    |code| {
                        code.child(
                            div()
                                .text_size(design::text::CAPTION)
                                .text_color(theme.muted)
                                .child(lang.clone()),
                        )
                    },
                ),
                _ => boxed,
            }
            .into_any_element()
        }
    }
}

fn todo_drop(kind: &Kind, ladder: &design::Ladder) -> Option<view::Rems> {
    let Kind::Todo { .. } = kind else {
        return None;
    };
    let line = ladder.body.line?;
    (ladder.hit.0 > line.0).then(|| view::Rems((ladder.hit.0 - line.0) / 2.))
}

fn kind_type(kind: &Kind, ladder: &design::Ladder) -> Option<design::Type> {
    let touch = ladder.touch;
    let role = match kind {
        Kind::Title if touch => ladder.big_title,
        Kind::Title => design::Type::size(rem(32.)),
        Kind::Heading(1) if touch => ladder.heading,
        Kind::Heading(1) => design::Type::size(rem(26.)),
        Kind::Heading(2) if touch => ladder.title,
        Kind::Heading(2) => design::Type::size(rem(21.)),
        Kind::Heading(_) if touch => ladder.body,
        Kind::Heading(_) => design::Type::size(rem(17.)),
        _ => return None,
    };
    Some(role)
}

fn field(view: &Pages, row: &Row, cx: Cx, k: &Kit) -> Textarea {
    let id = row.id;
    let menu_open = view.menu.as_ref().is_some_and(|menu| menu.row == id);
    let (anywhere, edges) = crate::keys::claims(&row.block.kind, menu_open);
    let label = match row.block.kind {
        Kind::Title => words::TITLE,
        Kind::Heading(_) => words::HEADING,
        _ => words::PAGES,
    };
    let placeholder = match (&row.block.kind, view.focus == Some(id)) {
        (Kind::Title, _) => words::UNTITLED,
        (Kind::Paragraph, true) => words::TYPE_HERE,
        _ => "",
    };
    let changed = cx.listener(
        move |view: &mut Pages, change: &view::wire::TextChange, window, cx| {
            view.changed(id, change, window, cx)
        },
    );
    let keyed = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, window, cx| {
        let key = view::wire::keyboard::KeyState::from(&event.keystroke);
        view.keyed(id, &key, window, cx)
    });
    let area = Textarea::new(ElementId::Name(field_id(id).into()), &row.field, label)
        .quiet()
        .caret_only()
        .placeholder(placeholder)
        .claims(anywhere)
        .on_change(changed)
        .on_key(keyed);
    let _ = k;
    edges
        .into_iter()
        .fold(area, |area, (edge, claim): (Edge, _)| {
            area.claim_at(edge, claim)
        })
}

fn table(row: &Row, cx: Cx, k: &Kit) -> AnyElement {
    let id = row.id;
    let theme = k.theme;
    let lines = row.cells.iter().enumerate().map(|(line, cells)| {
        div()
            .flex()
            .border_b_1()
            .border_color(theme.border)
            .when(line == 0, |head| {
                head.font_weight(FontWeight::SEMIBOLD).bg(theme.surface)
            })
            .children(cells.iter().enumerate().map(|(column, cell)| {
                let changed =
                    cx.listener(move |view: &mut Pages, _: &view::wire::TextChange, _, cx| {
                        view.cell_changed(id, line, column, cx)
                    });
                div()
                    .flex_1()
                    .min_w_0()
                    .p(space::XS)
                    .border_r_1()
                    .border_color(theme.border)
                    .child(
                        view::Input::new(
                            ElementId::Name(cell_id(id, line, column).into()),
                            cell,
                            words::TABLE_CELL,
                        )
                        .caret_only()
                        .on_change(changed)
                        .w_full(),
                    )
            }))
    });
    div()
        .flex_1()
        .min_w_0()
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .children(lines)
        .into_any_element()
}

fn picture(view: &Pages, row: &Row, url: &str, k: &Kit) -> AnyElement {
    let shown = crate::edit::picture_path(url);
    let image: Option<Arc<Image>> = shown
        .and_then(|path| {
            view.pictures
                .get(&path)
                .and_then(|loaded| loaded.ready().cloned())
        })
        .flatten();
    let alt = row.block.inline.text.clone();
    match image {
        Some(image) => img(image)
            .id(ElementId::Name(format!("pages-image-{}", row.id).into()))
            .max_w_full()
            .rounded_md()
            .into_any_element(),
        None => div()
            .flex_1()
            .p(space::MD)
            .bg(k.theme.surface)
            .rounded_md()
            .text_color(k.theme.muted)
            .child(match alt.is_empty() {
                true => url.to_owned(),
                false => alt,
            })
            .into_any_element(),
    }
}

fn toolbar(cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let mark = |id: &'static str, glyph: &'static str, label: &'static str, mark: Mark, cx: Cx| {
        let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.mark_selection(mark.clone(), window, cx)
        });
        design::icon_button(
            id,
            design::icon(glyph, k.ladder.icon),
            label,
            &k.ladder,
            &theme,
            press,
        )
        .into_any_element()
    };
    let turn = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.turn_into_menu(cx));
    let comment =
        cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| view.start_comment(window, cx));
    let rule = || div().w(px(1.)).h(rem(18.)).bg(theme.border);
    div()
        .id("pages-format")
        .absolute()
        .bottom_full()
        .left_0()
        .mb(space::XS)
        .flex()
        .items_center()
        .gap(space::XXS)
        .p(space::XXS)
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .child(
            design::button(
                "pages-format-turn",
                words::TURN_INTO,
                &k.ladder,
                &theme,
                turn,
            )
            .small(),
        )
        .child(rule())
        .child(mark(
            "pages-format-bold",
            "bold",
            words::BOLD,
            Mark::Strong,
            cx,
        ))
        .child(mark(
            "pages-format-italic",
            "italic",
            words::ITALIC,
            Mark::Emphasis,
            cx,
        ))
        .child(mark(
            "pages-format-strike",
            "strikethrough",
            words::STRIKE,
            Mark::Strikethrough,
            cx,
        ))
        .child(mark(
            "pages-format-code",
            "code",
            words::CODE,
            Mark::Code,
            cx,
        ))
        .child(mark(
            "pages-format-link",
            "link",
            words::LINK,
            Mark::Link(String::new()),
            cx,
        ))
        .child(rule())
        .child(design::icon_button(
            "pages-format-comment",
            design::icon("message-square-plus", k.ladder.icon),
            words::COMMENT,
            &k.ladder,
            &theme,
            comment,
        ))
        .into_any_element()
}

fn menu(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let choices = view.menu_choices();
    let active = view.menu.as_ref().map_or(0, |menu| menu.active);
    let title = match view.menu.as_ref().map(|menu| menu.kind) {
        Some(MenuKind::Pages) => words::PAGES_TO_LINK,
        Some(MenuKind::People) => words::PEOPLE,
        Some(MenuKind::TurnInto) => words::TURN_INTO,
        _ => words::BLOCKS,
    };
    let rows = choices.iter().enumerate().map(|(index, choice)| {
        let pick = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
            view.pick(index, window, cx)
        });
        let (glyph, label) = match choice {
            Choice::Block(label, glyph, _) => (*glyph, (*label).to_owned()),
            Choice::SubPage => ("file-plus", words::SUB_PAGE.to_owned()),
            Choice::Page(_, title) => ("file-text", title.clone()),
            Choice::Person(person) => {
                let click: mention_view::Click = Box::new(pick);
                return mention_view::Item {
                    id: ElementId::Name(format!("pages-menu-{index}").into()),
                    label: person.shown().into(),
                    hint: person.hint.clone().map(Into::into),
                    picture: person.picture.clone(),
                    selected: index == active,
                    on_click: Some(click),
                }
                .into_any_element();
            }
        };
        div()
            .id(ElementId::Name(format!("pages-menu-{index}").into()))
            .min_h(k.ladder.row)
            .px(space::MD)
            .flex()
            .items_center()
            .gap(space::MD)
            .cursor_pointer()
            .when(index == active, |row| row.bg(theme.accent_soft))
            .hover(move |style| style.bg(theme.surface))
            .on_click(pick)
            .child(design::icon(glyph, k.ladder.icon_row).text_color(theme.muted))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .into_any_element()
    });
    let empty = choices.is_empty();
    div()
        .id("pages-menu")
        .absolute()
        .top_full()
        .left_0()
        .mt(space::XS)
        .w(rem(280.))
        .max_h(rem(320.))
        .overflow_y_scroll()
        .py(space::XS)
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .role(Role::ListBox)
        .aria_label(title)
        .child(design::eyebrow(title, &k.ladder, &theme).px(space::MD))
        .children(rows)
        .when(empty, |menu| {
            menu.child(
                div()
                    .px(space::MD)
                    .text_color(theme.muted)
                    .child(words::NO_MATCH),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_a_finger_every_sized_kind_carries_its_own_line() {
        for kind in [
            Kind::Title,
            Kind::Heading(1),
            Kind::Heading(2),
            Kind::Heading(3),
        ] {
            let role = kind_type(&kind, &design::TOUCH).expect("a sized kind");
            assert!(role.line.is_some(), "{kind:?}");
        }
        assert_eq!(
            kind_type(&Kind::Title, &design::POINTER),
            Some(design::Type::size(rem(32.)))
        );
        assert_eq!(kind_type(&Kind::Paragraph, &design::TOUCH), None);
    }

    #[test]
    fn under_a_finger_a_todos_first_line_sits_centred_in_its_boxs_hit() {
        let todo = Kind::Todo {
            indent: 0,
            done: false,
        };
        let ladder = design::TOUCH;
        let drop = todo_drop(&todo, &ladder).expect("the hit is taller than a line");
        let line = ladder.body.line.expect("a finger's body has a line");
        assert_eq!(drop.0 * 2. + line.0, ladder.hit.0);
        assert_eq!(todo_drop(&todo, &design::POINTER), None);
        assert_eq!(todo_drop(&Kind::Paragraph, &ladder), None);
    }
}
