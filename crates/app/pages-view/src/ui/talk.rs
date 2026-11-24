//! A block's discussion, in the margin beside its block where the pane has room for the rail and
//! under it otherwise: its notes in order with their mentions drawn, a note still landing, the
//! field to add one with the shared @ picker, and Resolve.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Style};
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, MouseDownEvent, Stateful, Textarea};

use crate::{Cx, Kit, Pages, Side, words};

pub(crate) const DRAFT: &str = "pages-comment-draft";

pub(crate) const RAIL: f32 = 320.;
pub(crate) const GUTTER: f32 = 12.;
pub(crate) const LANE_AND_CARD: f32 = super::blocks::LANE_ROOM + RAIL + 2. * GUTTER;
pub(crate) const TALL: f64 = 440.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Beside,
    Inline,
    Panel,
}

pub(crate) fn placement(view: &Pages, k: &Kit) -> Place {
    let margins = super::pane_width(view) - super::blocks::column_w(view);
    match (view.side, !k.ladder.touch & (margins >= LANE_AND_CARD)) {
        (Side::Discussion, _) => Place::Panel,
        (_, true) => Place::Beside,
        (_, false) => Place::Inline,
    }
}

pub(crate) fn beside(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    card(view, block, cx, k)
        .absolute()
        .top_0()
        .left_full()
        .ml(px(super::blocks::LANE_ROOM + GUTTER))
        .w(px(RAIL))
        .into_any_element()
}

pub(crate) fn inline(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    card(view, block, cx, k).w_full().into_any_element()
}

fn card(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Stateful<Div> {
    let away = cx.listener(|view: &mut Pages, _: &MouseDownEvent, _, cx| view.pressed_away(cx));
    div()
        .id("pages-talk")
        .max_h(rem(TALL))
        .flex()
        .flex_col()
        .bg(k.theme.surface_raised)
        .border_1()
        .border_color(k.theme.border)
        .rounded_md()
        .shadow_md()
        .occlude()
        .on_mouse_down_out(away)
        .child(discussion(view, block, cx, k))
}

pub(crate) fn discussion(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.thread.resolved);
    let discussed = view.discussion_of(block).is_some();
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
    let copy = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        if let Some(link) = view.block_link(block) {
            cx.host().notify::<view::methods::ClipboardWrite>(link);
        }
    });
    let resolve = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.resolve(block, !resolved, cx)
    });
    let (glyph, label) = match resolved {
        true => ("rotate-ccw", words::REOPEN),
        false => ("check", words::RESOLVE),
    };
    let head = div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child(words::COMMENTS),
        )
        .when(discussed, |head| {
            head.child(design::icon_button(
                "pages-talk-resolve",
                design::icon(glyph, k.ladder.icon_row),
                label,
                &k.ladder,
                &theme,
                resolve,
            ))
        })
        .child(design::icon_button(
            "pages-talk-link",
            design::icon("link", k.ladder.icon_row),
            words::COPY_LINK,
            &k.ladder,
            &theme,
            copy,
        ))
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-talk-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &theme,
                close,
            ))
        });
    let notes = view.talk.notes.ready().cloned().unwrap_or_default();
    let pending = view
        .talk
        .pending
        .as_ref()
        .filter(|pending| pending.block == block);
    let me = view.me.unwrap_or_default();
    let landing = pending.map(|pending| {
        said(view, me, &pending.text, &pending.marks, k)
            .opacity(0.6)
            .child(design::quiet(words::SENDING, &theme))
    });
    let folded = (notes.len() > 3) & !view.talk.unfolded;
    let unfold = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.talk.unfolded = true;
        cx.notify();
    });
    let hidden = notes.len().saturating_sub(2);
    let shown: Vec<&pages::Note> = match folded {
        true => notes.iter().take(1).chain(notes.last()).collect(),
        false => notes.iter().collect(),
    };
    let more = folded.then(|| {
        div()
            .id("pages-talk-more")
            .role(Role::Button)
            .focusable()
            .aria_label(words::more(hidden))
            .cursor_pointer()
            .on_click(unfold)
            .child(design::quiet(words::more(hidden), &theme))
    });
    let list = div()
        .id("pages-talk-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::MD)
        .when(resolved, |list| list.opacity(0.6))
        .children(
            (shown.iter().take(1)).map(|note| said(view, note.by, &note.text, &note.marks, k)),
        )
        .children(more)
        .children(
            (shown.iter().skip(1)).map(|note| said(view, note.by, &note.text, &note.marks, k)),
        )
        .children(landing);
    let refused = view.talk.refused.clone().map(|why| {
        div()
            .px(space::MD)
            .py(space::XS)
            .bg(theme.warning_soft)
            .child(why)
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(list)
        .children(refused)
        .child(draft(view, cx, k))
}

fn said(view: &Pages, by: u64, text: &str, marks: &[Marked], k: &Kit) -> Div {
    let name = view
        .names
        .get(&by)
        .cloned()
        .unwrap_or_else(|| by.to_string());
    let mentions = marks
        .iter()
        .filter(|marked| matches!(marked.style, Style::Mention(_)))
        .map(|marked| marked.start as usize..marked.end as usize);
    let words = mention_view::drawn(text.to_owned(), mentions, &k.theme);
    div()
        .flex()
        .gap(space::SM)
        .child(design::avatar(&name, k.ladder.avatar, &k.theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().whitespace_normal().child(words)),
        )
}

fn draft(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.send_comment(cx));
    let keyed = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        view.comment_key(event, window, cx)
    });
    let changed =
        cx.listener(|view: &mut Pages, _: &view::wire::TextChange, _, cx| view.comment_changed(cx));
    let choices = view.comment_menu();
    let menu_open = !choices.is_empty();
    let mut field = Textarea::new(DRAFT, &view.talk.draft, words::COMMENT_ON)
        .placeholder(words::MENTION_HINT)
        .on_change(changed)
        .on_key(keyed);
    if menu_open {
        field = field.claims(mention_view::menu_claims());
    }
    let menu = menu_open.then(|| people(view, &choices, cx, k));
    div()
        .id("pages-talk-draft")
        .relative()
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::SM)
        .border_t_1()
        .border_color(theme.border)
        .child(design::field(field, &k.ladder, &theme))
        .children(menu)
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(told(view, k))
                .child(
                    design::button("pages-talk-send", words::COMMENT, &k.ladder, &theme, send)
                        .small()
                        .busy(!view.talk.can_send()),
                ),
        )
        .into_any_element()
}

fn told(view: &Pages, k: &Kit) -> Stateful<Div> {
    let told = view.comment_told();
    let line = match told.is_empty() {
        true => words::TELLS_NO_ONE.to_owned(),
        false => words::tells(&told.join(", ")),
    };
    div()
        .id("pages-talk-told")
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(design::text::SECONDARY)
        .text_color(k.theme.muted)
        .child(line)
}

fn people(view: &Pages, choices: &[MentionChoice], cx: Cx, k: &Kit) -> AnyElement {
    let active = view.talk.menu_active;
    let rows: Vec<mention_view::Item> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let pick = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                view.pick_for_comment(index, window, cx)
            });
            let click: mention_view::Click = Box::new(pick);
            mention_view::Item {
                id: ElementId::Name(format!("pages-talk-mention-{index}").into()),
                label: choice.shown().into(),
                hint: choice.hint.clone().map(Into::into),
                picture: choice.picture.clone(),
                selected: index == active,
                on_click: Some(click),
            }
        })
        .collect();
    div()
        .id("pages-talk-mentions")
        .absolute()
        .bottom_full()
        .left_0()
        .w_full()
        .max_h(rem(240.))
        .overflow_y_scroll()
        .bg(k.theme.background)
        .border_1()
        .border_color(k.theme.border)
        .shadow_lg()
        .role(Role::ListBox)
        .aria_label(words::PEOPLE)
        .children(rows)
        .into_any_element()
}
