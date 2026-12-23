//! What the day's close draws: the line under Desk's rows and the card a press of it opens, beside
//! the line on a computer and on a sheet under a finger. A request is approved in approvals' own
//! view, framed here, since that view alone lists all it signs.
use view::design::{self, Ladder, LinkCard};
use view::faces::Wearer;
use view::motion::{Leg, Motion, Pose};
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Edges, FontWeight, Rems, Stateful};

use super::{Awaited, Carrying, LINE, Request, TITLE, Waiting, as_it_is, refusal};
use crate::Sidebar;

const NOTHING_WAITS: &str = "No replies or approvals needed.";
const CARD: Rems = design::rem(400.);
const FINISHED_FIRST: usize = 3;
const DUCK: Rems = design::rem(36.);
const SHEET_SHARE: f32 = 0.92;

impl Sidebar {
    pub(crate) fn day_line(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        if !self.day.stands() {
            return None;
        }
        let caption = self.day.caption();
        let said = match &caption {
            Some(caption) => format!("{TITLE}. {caption}"),
            None => TITLE.to_owned(),
        };
        let caption = caption.map(|caption| {
            div()
                .text_type(ladder.caption)
                .text_color(theme.sidebar_muted)
                .child(caption)
        });
        let words = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(design::sidebar_title(TITLE, true, theme).text_type(ladder.body))
            .children(caption);
        let hovered = theme.sidebar_raised;
        let line = div()
            .id(LINE)
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .py(design::space::SM)
            .border_color(theme.sidebar_border)
            .cursor_pointer()
            .hover(move |style| style.bg(hovered))
            .motion(design::slides())
            .child(self.day.nods.duck(DUCK, cx))
            .child(words)
            .child(design::icon("chevron-up", ladder.icon_row).text_color(theme.sidebar_muted))
            .role(view::Role::Button)
            .aria_label(said)
            .aria_expanded(self.day.open)
            .focusable()
            .on_click(cx.listener(|view, _, _, cx| view.open_day(cx)));
        let line = match ladder.touch {
            true => line.mt_auto().px(design::space::BLOCK).border_t_1(),
            false => {
                let drawn =
                    self.desk_sensor("desk-day-drawn", |view, bounds| view.day.line = bounds, cx);
                line.px(design::space::SM).border_y_1().child(drawn)
            }
        };
        Some(design::pressed(line, ladder))
    }

    pub(crate) fn day_sheet(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.day.open {
            return None;
        }
        let close = cx.listener(|view, _: &(), window, cx| view.close_day(window, cx));
        let held = self.day_parts(ladder, theme, cx).id("day-sheet-fits");
        let held = fitted(held, |size, style| style.max_h(size.height * SHEET_SHARE));
        let sheet = design::sheet("day-card", TITLE, ladder, theme)
            .on_dismiss(close)
            .child(held);
        Some(sheet.into_any_element())
    }

    pub(crate) fn day_card(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.day.open {
            return None;
        }
        let card = self
            .day_parts(&design::POINTER, theme, cx)
            .id("day-card")
            .w(CARD)
            .flex_initial()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_color(theme.foreground)
            .shadow_lg()
            .occlude()
            .motion(design::arrives());
        let clear = Edges::all(design::space::SM);
        let card = div()
            .id("day-card-fits")
            .py(design::space::SM)
            .flex()
            .flex_col()
            .child(card);
        let card = fitted(card, |size, style| style.max_h(size.height));
        let beside = anchored()
            .position(self.day.line.bottom_right())
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window_with_margin(clear)
            .anchor(Anchor::BottomLeft)
            .child(card);
        Some(deferred(beside).into_any_element())
    }

    fn day_parts(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let body = div()
            .id("day-body")
            .flex_initial()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .px(inset(ladder))
            .children(self.finished_today(ladder, theme, cx))
            .child(self.waiting_for_you(ladder, theme, cx))
            .children(self.in_progress(ladder, theme, cx));
        let ends = cx.listener(|view, _: &ClickEvent, window, cx| view.call_it_a_day(window, cx));
        let foot = div()
            .flex()
            .flex_none()
            .flex_col()
            .px(inset(ladder))
            .py(design::space::LG)
            .child(
                design::button("day-ends", "Call it a day", ladder, theme, ends)
                    .kind(design::Kind::Primary),
            );
        div()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.day_head(ladder, theme))
            .child(body)
            .child(foot)
    }

    fn day_head(&self, ladder: &Ladder, theme: &Theme) -> Div {
        let date = as_it_is(&self.day.today).map(|today| {
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::day(today.now))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(design::space::SM)
            .px(inset(ladder))
            .py(design::space::LG)
            .child(design::heading("day-title", TITLE, 1, theme).text_type(ladder.title))
            .children(date)
    }

    fn finished_today(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let title = "Finished today";
        if let Some(refused) = refusal(&self.day.today) {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_today(cx));
            let line =
                design::refused("day-today", design::sentence(refused), ladder, theme, again);
            return Some(section(title, ladder, theme).child(line));
        }
        let finished = &self.day.today.ready()?.finished;
        if finished.is_empty() {
            return None;
        }
        let shown = match self.day.all_finished {
            true => finished.len(),
            false => FINISHED_FIRST.min(finished.len()),
        };
        let rows = finished.iter().take(shown).enumerate();
        let rows = rows.map(|(turn, (task, title))| {
            let link = self.link(task_contract::PROGRAM, &[task.to_string()]);
            let open = cx
                .listener(move |view, _: &ClickEvent, _, cx| view.leave_day_for(link.clone(), cx));
            row(format!("day-done-{task}"), turn, ladder, theme)
                .child(checked(turn, ladder, theme))
                .child(
                    design::row_title(title.clone(), ladder, theme)
                        .flex_1()
                        .min_w_0(),
                )
                .aria_label(title.clone())
                .on_click(open)
        });
        let rows: Vec<Stateful<Div>> = rows.collect();
        let rest = finished.len() - shown;
        let more = (rest > 0).then(|| {
            let words = format!("{rest} more");
            let all = cx.listener(|view, _: &ClickEvent, _, cx| view.show_all_finished(cx));
            row("day-done-more", shown, ladder, theme)
                .child(design::row_caption(words.clone(), ladder, theme))
                .aria_label(words)
                .on_click(all)
        });
        Some(section(title, ladder, theme).children(rows).children(more))
    }

    fn waiting_for_you(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let section = section("Waiting for you", ladder, theme);
        let refused = refusal(&self.day.waiting).map(design::sentence);
        let waiting = self.day.waiting.ready();
        let refused = match (refused, waiting.map(Vec::as_slice)) {
            (Some(refused), _) => {
                let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_waiting(cx));
                Some(design::refused(
                    "day-waiting",
                    refused,
                    ladder,
                    theme,
                    again,
                ))
            }
            (None, None) => {
                return section.child(design::spinner("day-waiting-reads", crate::LOADING, theme));
            }
            (None, Some([])) => {
                let nothing = design::row_title(NOTHING_WAITS, ladder, theme);
                return section.child(nothing.id("day-nothing-waits").motion(design::arrives()));
            }
            (None, Some(_)) => None,
        };
        let rows = waiting.into_iter().flatten().enumerate();
        let rows = rows.map(|(turn, waiting)| match waiting {
            Waiting::Approval(request) => self.request_card(turn, request, ladder, theme, cx),
            Waiting::Reply(awaited) => self.awaited_row(turn, awaited, ladder, theme, cx),
        });
        section.children(rows).children(refused)
    }

    fn request_card(
        &self,
        turn: usize,
        request: &Request,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let n = request.n;
        let link = self.link(approvals_contract::PROGRAM, &[n.to_string()]);
        let caption = format!("{} · Approval", request.asker);
        let toggle = cx.listener(move |view, _: &ClickEvent, _, cx| view.toggle_request(n, cx));
        let opened = link.clone();
        let open =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.leave_day_for(opened.clone(), cx));
        let id = format!("day-request-{n}");
        let card = link.as_deref().map(|link| {
            let card = LinkCard {
                link,
                label: Some(&request.why),
                caption: Some(&caption),
                standing: None,
                unfolded: self.day.shows_request(n),
                whole: true,
                arriving: false,
                frame_h: |size| size.height,
            };
            design::link_card(&id, card, ladder, theme, toggle, open)
        });
        div()
            .id(format!("{id}-row"))
            .pb(design::space::XS)
            .motion(design::appears_in_turn(Some(turn), design::slides()))
            .children(card)
    }

    fn awaited_row(
        &self,
        turn: usize,
        awaited: &Awaited,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = Some(awaited.link.clone());
        let open =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.leave_day_for(link.clone(), cx));
        let from = match &awaited.owner {
            Some(owner) => format!("{owner} · Reply"),
            None => "Reply".to_owned(),
        };
        let words = design::row_words(design::row_title(awaited.title.clone(), ladder, theme))
            .child(design::row_caption(from.clone(), ladder, theme));
        row(format!("day-reply-{}", awaited.task), turn, ladder, theme)
            .child(words)
            .child(design::chevron(ladder, theme))
            .aria_label(format!("{}, {from}", awaited.title))
            .on_click(open)
    }

    fn in_progress(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let title = "In progress";
        let refused = refusal(&self.day.carrying).map(|refused| {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_carrying(cx));
            let sentence = design::sentence(refused);
            design::refused("day-carrying", sentence, ladder, theme, again)
        });
        let carrying = self.day.carrying.ready();
        let rows = carrying.into_iter().flatten().enumerate();
        let rows = rows.map(|(turn, carrying)| self.carrier_row(turn, carrying, ladder, theme, cx));
        let rows: Vec<Stateful<Div>> = rows.collect();
        if rows.is_empty() & refused.is_none() {
            return None;
        }
        let section = section(title, ladder, theme);
        Some(section.children(rows).children(refused))
    }

    fn carrier_row(
        &self,
        turn: usize,
        carrying: &Carrying,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = self.link(task_contract::PROGRAM, &[carrying.task.to_string()]);
        let open =
            cx.listener(move |view, _: &ClickEvent, _, cx| view.leave_day_for(link.clone(), cx));
        let name = &carrying.who.card.name;
        let more = (carrying.more > 0).then(|| format!("{} more", carrying.more));
        let said = match &more {
            Some(more) => format!("{name}: {}, {more}", carrying.title),
            None => format!("{name}: {}", carrying.title),
        };
        let wearer = Wearer::of(&carrying.who, self.portraits.as_ref(), cx);
        let face = design::face(wearer, ladder.avatar_inline, theme);
        let name = div()
            .flex_none()
            .text_type(ladder.body)
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.clone());
        let doing = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(carrying.title.clone());
        let more = more.map(|more| design::row_caption(more, ladder, theme).flex_none());
        row(
            format!("day-carrying-{}", carrying.who.number),
            turn,
            ladder,
            theme,
        )
        .child(face)
        .child(name)
        .child(doing)
        .children(more)
        .aria_label(said)
        .on_click(open)
    }
}

fn section(title: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div().flex().flex_none().flex_col().child(
        div()
            .pb(design::space::XS)
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .font_weight(theme.strong)
            .child(title),
    )
}

fn inset(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => design::SHEET_INSET,
        false => design::space::LG,
    }
}

fn row(id: impl Into<ElementId>, turn: usize, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let hovered = theme.surface;
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .py(design::space::XS)
        .cursor_pointer()
        .hover(move |style| style.bg(hovered))
        .motion(design::appears_in_turn(Some(turn), design::slides()))
        .role(view::Role::Button)
        .when(ladder.touch, |row| row.min_h(ladder.hit))
        .focusable();
    design::pressed(row, ladder)
}

fn checked(turn: usize, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let mut stamped = design::TAP;
    stamped.delay_ms = design::ARRIVE.duration_ms + design::STAGGER_MS * turn as u32;
    let stamps = Motion {
        enter: Some(Leg {
            pose: Pose {
                scale: Some(0.),
                ..Pose::default()
            },
            timing: stamped,
            alternate: false,
        }),
        ..Motion::default()
    };
    div()
        .id("checked")
        .flex_none()
        .motion(stamps)
        .child(design::icon("circle-check", ladder.icon).text_color(theme.success))
}
