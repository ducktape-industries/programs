//! A block's discussion, floating at the pin of the block it is on (in a sheet on a phone): its
//! notes in order with their mentions drawn, a note still landing, the field to add one with the
//! shared @ picker, and Resolve.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Style};
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Textarea};

use crate::{Cx, Kit, Pages, words};

pub(crate) const DRAFT: &str = "pages-comment-draft";

pub(crate) fn popover(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    deferred(
        div()
            .id("pages-talk")
            .absolute()
            .top_full()
            .right_0()
            .mt(space::XS)
            .w(rem(320.))
            .max_h(rem(440.))
            .flex()
            .flex_col()
            .bg(k.theme.surface_raised)
            .border_1()
            .border_color(k.theme.border)
            .rounded_md()
            .shadow_md()
            .occlude()
            .child(discussion(view, block, cx, k)),
    )
    .into_any_element()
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
            notes
                .iter()
                .map(|note| said(view, note.by, &note.text, &note.marks, k)),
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
            div().flex().justify_end().child(
                design::button("pages-talk-send", words::COMMENT, &k.ladder, &theme, send)
                    .small()
                    .busy(view.talk.pending.is_some()),
            ),
        )
        .into_any_element()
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
