//! A block's discussion, in the margin beside its block where the pane has room for the rail and
//! under it otherwise: its notes drawn as chat messages with their mentions, a note still landing,
//! the field to add one with the shared @ picker, and Resolve.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Style};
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

pub(crate) struct Message<'a> {
    pub(crate) key: String,
    pub(crate) by: u64,
    pub(crate) height: Option<u64>,
    pub(crate) text: &'a str,
    pub(crate) marks: &'a [Marked],
}

impl<'a> Message<'a> {
    pub(crate) fn of(key: String, note: &'a Note) -> Self {
        Self {
            key,
            by: note.by,
            height: Some(note.height),
            text: &note.text,
            marks: &note.marks,
        }
    }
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

fn discussion(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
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
        .children(tools(view, block, cx, k))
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
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(notes(view, block, false, cx, k))
        .children(refused(view, k))
        .child(draft(view, cx, k))
}

pub(crate) fn tools(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Vec<AnyElement> {
    let theme = k.theme;
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.thread.resolved);
    let discussed = view.discussion_of(block).is_some();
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
    let resolve = discussed.then(|| {
        design::icon_button(
            "pages-talk-resolve",
            design::icon(glyph, k.ladder.icon_row),
            label,
            &k.ladder,
            &theme,
            resolve,
        )
        .into_any_element()
    });
    let link = design::icon_button(
        "pages-talk-link",
        design::icon("link", k.ladder.icon_row),
        words::COPY_LINK,
        &k.ladder,
        &theme,
        copy,
    )
    .into_any_element();
    resolve.into_iter().chain([link]).collect()
}

pub(crate) fn notes(view: &Pages, block: BlockId, whole: bool, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.thread.resolved);
    let notes = view.talk.notes.ready().cloned().unwrap_or_default();
    let me = view.me.unwrap_or_default();
    let landing = (view.talk.pending.as_ref())
        .filter(|pending| pending.block == block)
        .map(|pending| {
            let sending = Message {
                key: "pages-talk-sending".to_owned(),
                by: me,
                height: None,
                text: &pending.text,
                marks: &pending.marks,
            };
            message(view, sending, None, None, k).opacity(0.6)
        });
    let folded = !whole & (notes.len() > 3) & !view.talk.unfolded;
    let unfold = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.talk.unfolded = true;
        cx.notify();
    });
    let hidden = notes.len().saturating_sub(2);
    let shown: Vec<(usize, &Note)> = match folded {
        true => (notes.iter().enumerate().take(1))
            .chain(notes.iter().enumerate().next_back())
            .collect(),
        false => notes.iter().enumerate().collect(),
    };
    let between = match folded {
        true => Some(
            div()
                .id("pages-talk-more")
                .role(Role::Button)
                .focusable()
                .aria_label(words::more(hidden))
                .cursor_pointer()
                .on_click(unfold)
                .child(design::quiet(words::more(hidden), &theme))
                .into_any_element(),
        ),
        false => {
            (whole & (notes.len() > 1)).then(|| split(notes.len() as u64 - 1, k).into_any_element())
        }
    };
    let drawn = |(at, note): &(usize, &Note)| {
        let key = format!("pages-talk-note-{at}");
        message(view, Message::of(key, note), None, None, k)
    };
    div()
        .id("pages-talk-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::LG)
        .when(resolved, |list| list.opacity(0.6))
        .children(shown.iter().take(1).map(drawn))
        .children(between)
        .children(shown.iter().skip(1).map(drawn))
        .children(landing)
}

fn split(replies: u64, k: &Kit) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .text_size(design::text::CAPTION)
        .text_color(k.theme.muted)
        .child(words::replies(replies))
        .child(div().h(px(1.)).flex_1().bg(k.theme.border))
}

pub(crate) fn message(
    view: &Pages,
    said: Message,
    above: Option<AnyElement>,
    below: Option<AnyElement>,
    k: &Kit,
) -> Div {
    let theme = k.theme;
    let name = view.name_of(said.by);
    let who = chat::Principal::Account(said.by);
    let agent = matches!(
        view.roster.kind(&who),
        Some(chat::Kind::Program {
            category: chat::Category::Agent,
            ..
        })
    );
    let face = match agent {
        true => design::agent_avatar(&name, None, k.ladder.avatar, &theme),
        false => design::avatar(&name, k.ladder.avatar, &theme),
    };
    let badge = view.roster.badge(&who).map(|label| {
        let (foreground, background) = match agent {
            true => (theme.agent, theme.agent_soft),
            false => (theme.muted, theme.surface_raised),
        };
        let id = ElementId::Name(format!("{}-badge", said.key).into());
        design::badge(id, label, &k.ladder, foreground, background)
    });
    let when = match said.height {
        Some(height) => words::at_block(height),
        None => words::SENDING.to_owned(),
    };
    let mentions = (said.marks.iter())
        .filter(|marked| matches!(marked.style, Style::Mention(_)))
        .map(|marked| marked.start as usize..marked.end as usize);
    let text = mention_view::drawn(said.text.to_owned(), mentions, &theme);
    let who = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .min_w_0()
        .child(div().font_weight(FontWeight::MEDIUM).child(name))
        .children(badge)
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .whitespace_nowrap()
                .child(when),
        );
    div().flex().gap(space::MD).child(face).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(who)
            .children(above)
            .child(div().whitespace_normal().child(text))
            .children(below),
    )
}

pub(crate) fn refused(view: &Pages, k: &Kit) -> Option<Div> {
    view.talk.refused.clone().map(|why| {
        div()
            .px(space::MD)
            .py(space::XS)
            .bg(k.theme.warning_soft)
            .child(why)
    })
}

pub(crate) fn draft(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.send_comment(cx));
    let keyed = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        view.comment_key(event, window, cx)
    });
    let changed =
        cx.listener(|view: &mut Pages, _: &view::wire::TextChange, _, cx| view.comment_changed(cx));
    let choices = view.comment_menu();
    let menu_open = !choices.is_empty();
    let hint = match view.talk.on == Some(pages::TITLE) {
        true => words::PAGE_HINT,
        false => words::MENTION_HINT,
    };
    let mut field = Textarea::new(DRAFT, &view.talk.draft, words::COMMENT_ON)
        .placeholder(hint)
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
