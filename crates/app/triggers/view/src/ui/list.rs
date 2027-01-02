//! The virtualized trigger list: search and counts above sections, with a technical test on each row.
use triggers_contract::Line;
use view::design::{self, Column};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Stateful};

use super::parts::{pressed, to_come};
use super::{Look, empty};
use crate::listing::{By, Key, Section, Status};
use crate::{Route, Triggers, words};

const SEARCH: &str = "triggers-search";
const ROWS: &str = "triggers-rows";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Columns {
    Phone,
    Compact,
    Wide,
    Checked,
}

impl Columns {
    fn has_group(self) -> bool {
        matches!(self, Self::Wide | Self::Checked)
    }

    pub(super) fn has_checked(self) -> bool {
        self == Self::Checked
    }
}

pub(super) fn shown(
    view: &Triggers,
    columns: Columns,
    look: Look,
    cx: &mut Context<Triggers>,
) -> AnyElement {
    let Some(read) = view.list.read.ready() else {
        let content = match view.list.read.failed() {
            Some(refusal) => {
                let why = design::sentence(refusal);
                let why = say!(triggers_did_not_read, why = design::clause(&why));
                let retry = pressed(cx, Triggers::read_list);
                design::refused(ROWS, why, look.ladder, look.theme, retry).into_any_element()
            }
            None => to_come("triggers-list-reading", look)
                .rows(design::Lead::Icon, design::placeholder::PAGE)
                .build()
                .into_any_element(),
        };
        return div()
            .p(design::space::BLOCK)
            .child(content)
            .into_any_element();
    };
    if read.lines.is_empty() {
        return empty(
            "triggers-none",
            say!(nothing_is_watched_yet),
            say!(tell_an_agent_to_notice),
            look,
        );
    }
    let no_match = view.list.keys.is_empty();
    let body = match no_match {
        true => empty(
            "triggers-no-match",
            say!(no_matches),
            say!(try_another_search),
            look,
        ),
        false => rows(view, columns, look, cx),
    };
    let has_no_groups = (view.arrangement.by == By::Group)
        & view
            .list
            .groups
            .keys()
            .all(|section| matches!(section, Section::Group(None)));
    div()
        .size_full()
        .min_h_0()
        .flex()
        .flex_col()
        .child(toolbar(view, read.lines.len(), columns, look, cx))
        .when(has_no_groups, |list| {
            list.child(
                design::quiet(say!(how_to_group), look.theme)
                    .text_type(look.ladder.secondary)
                    .px(design::space::BLOCK)
                    .pb(design::space::XS),
            )
        })
        .when(!no_match & (columns != Columns::Phone), |list| {
            list.child(column_head(view.arrangement.by, columns, look))
        })
        .child(body)
        .into_any_element()
}

fn toolbar(
    view: &Triggers,
    total: usize,
    columns: Columns,
    look: Look,
    cx: &mut Context<Triggers>,
) -> Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let changed = cx.listener(|view: &mut Triggers, _: &TextChange, _, cx| view.lay_list(cx));
    let input = Input::new(SEARCH, &view.list.sought, say!(search_triggers))
        .placeholder(say!(search_hint))
        .on_change(changed);
    let clear = pressed(cx, |view, cx| {
        view.list.sought.reset("");
        view.lay_list(cx);
    });
    let clear = design::icon_button(
        "triggers-clear",
        design::icon("x", ladder.icon),
        say!(clear_search),
        ladder,
        theme,
        clear,
    );
    let clear = (!view.list.sought.text().is_empty()).then_some(clear);
    let search = div().w_full().min_w_0().max_w(design::rem(360.)).child(
        design::field(input, ladder, theme)
            .lead("search")
            .with_clear(clear),
    );
    let counts = &view.list.found;
    let total = design::grouped(total as u64);
    let shown = match (view.list.searching(), columns) {
        (true, _) => say!(
            of_triggers,
            found = design::grouped(counts.all as u64),
            total
        ),
        (false, Columns::Compact) => total,
        (false, _) => say!(triggers_total, count = counts.all),
    };
    let picked = usize::from(view.arrangement.by == By::Group);
    let choices = [
        ("triggers-by-status", say!(status)),
        ("triggers-by-group", say!(group)),
    ];
    let choices = choices.map(|(id, title)| (ElementId::from(id), SharedString::from(title)));
    let pick = cx.processor(|view: &mut Triggers, at: usize, _, cx| {
        view.arrangement.by = if at == 0 { By::Status } else { By::Group };
        view.lay_list(cx);
    });
    let by = design::segmented(
        "triggers-by",
        say!(group_by),
        ladder,
        theme,
        Some(picked),
        choices,
        pick,
    );
    let fold = pressed(cx, Triggers::fold_list);
    let (fold_label, fold_glyph) = match view.list.all_open(&view.arrangement) {
        true => (say!(collapse_all), "chevrons-up"),
        false => (say!(expand_all), "chevrons-down"),
    };
    let fold = match columns {
        Columns::Phone | Columns::Compact => design::icon_button(
            "triggers-fold-all",
            design::icon(fold_glyph, ladder.icon),
            fold_label,
            ladder,
            theme,
            fold,
        )
        .into_any_element(),
        _ => design::button("triggers-fold-all", fold_label, ladder, theme, fold)
            .kind(design::Kind::Quiet)
            .into_any_element(),
    };
    let short = matches!(columns, Columns::Phone | Columns::Compact);
    let stats = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::quiet(shown, theme))
        .children(tally(Status::Alert, counts.alerts, short, look))
        .children(tally(Status::Stopped, counts.stopped, short, look));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .flex_none()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.secondary)
        .child(search)
        .child(stats)
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .when(!short, |switch| {
                    switch.child(design::quiet(say!(group_by), theme))
                })
                .child(by)
                .children((counts.all > 0).then_some(fold)),
        )
}

fn glyph(status: Status) -> &'static str {
    match status {
        Status::Alert => "bell-ring",
        Status::Stopped => "triangle-alert",
        Status::Watching => "eye",
    }
}

fn tone(status: Status, theme: &Theme) -> Hsla {
    match status {
        Status::Alert => theme.danger,
        Status::Stopped => theme.warning,
        Status::Watching => theme.muted,
    }
}

fn tally_label(status: Status, count: usize) -> Option<String> {
    if count == 0 {
        return None;
    }
    match status {
        Status::Alert => Some(say!(alerts_total, count)),
        Status::Stopped => Some(say!(stopped_total, count)),
        Status::Watching => None,
    }
}

fn tally(status: Status, count: usize, short: bool, look: Look) -> Option<Stateful<Div>> {
    let label = tally_label(status, count)?;
    let shown = if short {
        design::grouped(count as u64)
    } else {
        label.clone()
    };
    Some(
        div()
            .id(glyph(status))
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .items_center()
            .gap(design::space::XXS)
            .text_color(tone(status, look.theme))
            .child(design::icon(glyph(status), look.ladder.icon))
            .child(shown),
    )
}

fn column_head(by: By, columns: Columns, look: Look) -> Div {
    // The rows end where the list's scroll bar begins, so their headings do too.
    let bar = design::of_px(design::bar_room(look.ladder.touch));
    let mut row = design::table_head(look.ladder, look.theme)
        .pl(design::space::BLOCK)
        .pr(design::space::BLOCK + bar)
        .child(design::cell(Column::Share(1.15), say!(trigger)))
        .child(design::cell(Column::Share(1.0), say!(test)));
    if columns.has_group() {
        let title = match by {
            By::Status => say!(group),
            By::Group => say!(status),
        };
        row = row.child(design::cell(Column::Fixed(design::rem(108.)), title));
    }
    row.child(design::cell(
        Column::Fixed(design::rem(88.)),
        say!(notify_column),
    ))
    .when(columns.has_group(), |row| {
        row.child(design::cell(
            Column::Fixed(design::rem(82.)),
            say!(since_column),
        ))
    })
    .when(columns.has_checked(), |row| {
        row.child(design::cell(
            Column::Fixed(design::rem(82.)),
            div().text_right().child(say!(checked_column)),
        ))
    })
}

#[derive(Clone)]
struct Rows {
    columns: Columns,
    ladder: design::Ladder,
    theme: Theme,
    items: design::Items,
}

fn rows(view: &Triggers, columns: Columns, look: Look, cx: &Context<Triggers>) -> AnyElement {
    let moved = cx.processor(|view: &mut Triggers, at: usize, _, cx| {
        view.list.active = at;
        view.list.drawn.scroll_to_reveal_item(at);
        cx.notify();
    });
    let pressed = cx.listener(|view: &mut Triggers, press: &design::Press, _, cx| {
        view.press_list(press.index, cx)
    });
    let list = design::composite("triggers-tree", Role::Tree, say!(triggers))
        .active(view.list.active, view.list.keys.len())
        .on_move(moved)
        .on_press(pressed);
    let draw = Rows {
        columns,
        ladder: *look.ladder,
        theme: *look.theme,
        items: list.items(),
    };
    let line = cx.processor(move |view: &mut Triggers, at: usize, _, cx| draw.line(view, at, cx));
    let row = move |at, window: &mut Window, app: &mut App| line(at, window, app);
    let rows = view::list(ROWS, view.list.drawn.clone(), row);
    design::focus_shown(list.build(), look.theme, |style| style)
        .min_h_0()
        .flex_1()
        .flex()
        .flex_col()
        .child(rows.flex_1().min_h_0())
        .into_any_element()
}

impl Rows {
    fn line(&self, view: &Triggers, at: usize, cx: &mut Context<Triggers>) -> AnyElement {
        let look = Look {
            ladder: &self.ladder,
            theme: &self.theme,
            alone: self.columns == Columns::Phone,
        };
        let Some(key) = view.list.keys.get(at) else {
            return div().into_any_element();
        };
        let element = match key {
            Key::Head(section) => section_head(view, section, self.columns, look),
            Key::Row(id) => {
                let Some(line) = view.list.read.ready().and_then(|read| read.lines.get(id)) else {
                    return div().into_any_element();
                };
                row(view, line, self.columns, look, cx)
            }
        };
        self.items
            .item(at, element, Role::TreeItem)
            .into_any_element()
    }
}

fn section_head(view: &Triggers, section: &Section, columns: Columns, look: Look) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    let expanded = view.list.expanded(&view.arrangement, section);
    let group = &view.list.groups[section];
    let count = match view.list.searching() {
        true => say!(
            of_triggers,
            found = design::grouped(group.found.all as u64),
            total = design::grouped(group.all as u64)
        ),
        false => design::grouped(group.found.all as u64),
    };
    let id = match section {
        Section::Status(Status::Alert) => "triggers-alerts".to_owned(),
        Section::Status(Status::Stopped) => "triggers-stopped".to_owned(),
        Section::Status(Status::Watching) => "triggers-watching".to_owned(),
        Section::Group(Some(name)) => format!("triggers-group-{name}"),
        Section::Group(None) => "triggers-ungrouped".to_owned(),
    };
    let mut label = vec![section.title().to_owned(), count.clone()];
    if !expanded {
        label.extend(tally_label(Status::Alert, group.found.alerts));
        label.extend(tally_label(Status::Stopped, group.found.stopped));
    }
    let wrong = |status, count| {
        let told = (!expanded).then(|| tally(status, count, ladder.touch, look));
        told.flatten()
    };
    let alerts = wrong(Status::Alert, group.found.alerts);
    let stopped = wrong(Status::Stopped, group.found.stopped);
    let fold = design::fold_mark(expanded, ladder.icon).text_color(theme.muted);
    let title = div()
        .min_w_0()
        .truncate()
        .font_weight(view::FontWeight::MEDIUM)
        .child(section.title().to_owned());
    let count = design::quiet(count, theme);
    let head = design::table_row(id, ladder, theme)
        .h(if ladder.touch {
            design::rem(42.)
        } else {
            design::rem(30.)
        })
        .px(design::space::BLOCK)
        .bg(theme.sidebar)
        .aria_expanded(expanded)
        .aria_selected(false)
        .aria_label(label.join(", "));
    // In the table of groups what is wrong stands under Status and Notify, to be read down.
    if columns.has_group() && view.arrangement.by == By::Group {
        let name = div()
            .flex()
            .items_center()
            .gap(design::space::MD)
            .child(fold)
            .child(title)
            .child(count);
        let after = design::rem(88.) + design::space::MD + design::rem(82.);
        return head
            .child(design::cell(Column::Share(1.15), name))
            .child(design::cell(Column::Share(1.0), div()))
            .child(design::cell(
                Column::Fixed(design::rem(108.)),
                div().children(alerts),
            ))
            .child(design::cell(Column::Fixed(after), div().children(stopped)))
            .when(columns.has_checked(), |head| {
                head.child(design::cell(Column::Fixed(design::rem(82.)), div()))
            });
    }
    head.child(fold)
        .child(title)
        .child(count)
        .children(alerts)
        .children(stopped)
}

fn row(
    view: &Triggers,
    line: &Line,
    columns: Columns,
    look: Look,
    cx: &mut Context<Triggers>,
) -> Stateful<Div> {
    let (ladder, theme) = (look.ladder, look.theme);
    let status = Status::of(line);
    let route = Route::Trigger(line.trigger);
    let selected = view.route.trigger() == Some(line.trigger);
    let recipient = Status::recipient(line)
        .map(|who| view.named(who))
        .unwrap_or_else(|| "—".to_owned());
    let label = design::heard([
        line.words.clone(),
        status.title().to_owned(),
        recipient.clone(),
    ]);
    let base = design::table_row(line.trigger.to_string(), ladder, theme)
        .min_h_0()
        .h(if columns == Columns::Phone {
            design::rem(56.)
        } else {
            design::rem(26.)
        })
        .px(design::space::BLOCK)
        .aria_label(label)
        .aria_selected(selected)
        .hover(|style| style.bg(theme.hover))
        .when(selected, |row| row.bg(theme.sidebar_raised))
        .when_some(view.link_to(route), |row, link| row.resource(link));
    let icon = design::icon(glyph(status), ladder.icon).text_color(tone(status, theme));
    let title = design::row_title(line.words.clone(), ladder, theme).truncate();
    let read = view.list.read.ready();
    let test = condition(line, read, look);
    if columns == Columns::Phone {
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(title)
            .child(test);
        return base
            .child(icon)
            .child(words)
            .child(
                div()
                    .max_w(design::rem(76.))
                    .truncate()
                    .text_color(theme.muted)
                    .child(recipient),
            )
            .child(design::chevron(ladder, theme));
    }
    let title = div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(design::space::XS)
        .child(
            div()
                .w(ladder.icon)
                .flex_none()
                .when(status != Status::Watching, |lead| lead.child(icon)),
        )
        .child(title);
    let mut row = base
        .child(design::cell(Column::Share(1.15), title))
        .child(design::cell(Column::Share(1.0), test));
    if columns.has_group() {
        let of = match view.arrangement.by {
            By::Status => line.group.as_deref().unwrap_or("—"),
            By::Group => status.title(),
        };
        row = row.child(design::cell(
            Column::Fixed(design::rem(108.)),
            of.to_owned(),
        ));
    }
    row.child(design::cell(Column::Fixed(design::rem(88.)), recipient))
        .when(columns.has_group(), |row| {
            let since = moment(Status::since(line), cx);
            row.child(design::cell(
                Column::Fixed(design::rem(82.)),
                div().text_color(tone(status, theme)).child(since),
            ))
        })
        .when(columns.has_checked(), |row| {
            let checked = view
                .list
                .checked
                .heard()
                .get(&line.trigger)
                .and_then(|(_, time)| *time);
            let checked = checked.filter(|time| (*time > line.set) & line.stopped.is_none());
            row.child(design::cell(
                Column::Fixed(design::rem(82.)),
                div()
                    .text_right()
                    .text_color(theme.muted)
                    .child(moment(checked, cx)),
            ))
        })
}

fn moment(time: Option<u64>, cx: &mut Context<Triggers>) -> String {
    time.and_then(|time| cx.timed(move |now| design::moment(time, now)))
        .unwrap_or_else(|| "—".to_owned())
}

fn condition(line: &Line, read: Option<&crate::listing::Read>, look: Look) -> Div {
    let test = div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .text_type(look.ladder.secondary)
        .text_color(look.theme.muted);
    let Some(part) = line.when.first() else {
        return test.child("—");
    };
    let (figure, limit) = words::test(part, false, |id| read.and_then(|read| read.figures.get(id)));
    let more = line.when.len().saturating_sub(1);
    test.child(design::mono(figure).min_w_0().truncate())
        .child(design::mono(limit).flex_none())
        .children((more > 0).then(|| div().flex_none().child(format!("+{more}"))))
}
