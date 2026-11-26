//! A block's discussion, a box across the page right under its block: its notes drawn as chat
//! messages with their mentions, a note still landing, the field to add one with the shared @
//! picker, its link and Resolve.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Style};
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea};

use crate::{Cx, Kit, Opened, Pages, words};

pub(crate) const GUTTER: f32 = 12.;
pub(crate) const TALL: f64 = 440.;

pub(crate) fn draft_id(block: BlockId) -> ElementId {
    ElementId::Name(format!("pages-comment-draft-{block}").into())
}

fn id(block: BlockId, part: &str) -> ElementId {
    ElementId::Name(format!("pages-talk-{block}{part}").into())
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

pub(crate) fn boxed(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let opened = view.talk.open.get(&block)?;
    let boxed = div()
        .id(id(block, ""))
        .w_full()
        .max_h(rem(TALL))
        .flex()
        .flex_col()
        .bg(k.theme.surface_raised)
        .border_1()
        .border_color(k.theme.border)
        .rounded_md()
        .occlude()
        .role(Role::Group)
        .aria_label(words::COMMENTS)
        .child(discussion(view, block, opened, cx, k));
    Some(boxed.into_any_element())
}

fn discussion(view: &Pages, block: BlockId, opened: &Opened, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let close =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.close_box(block, cx));
    let head = div()
        .id(id(block, "-head"))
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
        .when(opened.closable(), |head| {
            head.child(design::icon_button(
                id(block, "-close"),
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
        .child(notes(view, block, opened, cx, k))
        .children(refused(opened, k))
        .child(draft(view, block, opened, cx, k))
}

fn tools(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Vec<AnyElement> {
    let theme = k.theme;
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.resolved);
    let discussed = view.discussion_of(block).is_some();
    let resolve = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.resolve(block, !resolved, cx)
    });
    let (glyph, label) = match resolved {
        true => ("rotate-ccw", words::REOPEN),
        false => ("check", words::RESOLVE),
    };
    let resolve = discussed.then(|| {
        design::icon_button(
            id(block, "-resolve"),
            design::icon(glyph, k.ladder.icon_row),
            label,
            &k.ladder,
            &theme,
            resolve,
        )
        .into_any_element()
    });
    let copy = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        if let Some(link) = view.block_link(block) {
            cx.host().notify::<view::methods::ClipboardWrite>(link);
        }
    });
    let link = design::icon_button(
        id(block, "-link"),
        design::icon("link", k.ladder.icon_row),
        words::COPY_LINK,
        &k.ladder,
        &theme,
        copy,
    )
    .into_any_element();
    resolve.into_iter().chain([link]).collect()
}

fn notes(view: &Pages, block: BlockId, opened: &Opened, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let notes = opened.notes.ready().cloned().unwrap_or_default();
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.resolved);
    let me = view.me.unwrap_or_default();
    let landing = opened.pending.as_ref().map(|pending| {
        let sending = Message {
            key: format!("pages-talk-{block}-sending"),
            by: me,
            height: None,
            text: &pending.text,
            marks: &pending.marks,
        };
        message(view, sending, None, None, k).opacity(0.6)
    });
    let folded = (notes.len() > 3) & !opened.unfolded;
    let unfold = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        if let Some(opened) = view.talk.open.get_mut(&block) {
            opened.unfolded = true;
        }
        cx.notify();
    });
    let hidden = notes.len().saturating_sub(2);
    let shown: Vec<(usize, &Note)> = match folded {
        true => (notes.iter().enumerate().take(1))
            .chain(notes.iter().enumerate().next_back())
            .collect(),
        false => notes.iter().enumerate().collect(),
    };
    let between = folded.then(|| {
        div()
            .id(id(block, "-more"))
            .role(Role::Button)
            .focusable()
            .aria_label(words::more(hidden))
            .cursor_pointer()
            .on_click(unfold)
            .child(design::quiet(words::more(hidden), &theme))
    });
    let drawn = |(at, note): &(usize, &Note)| {
        let key = format!("pages-talk-{block}-note-{at}");
        message(view, Message::of(key, note), None, None, k)
    };
    div()
        .id(id(block, "-list"))
        .when(resolved, |list| list.opacity(0.6))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::LG)
        .children(shown.iter().take(1).map(drawn))
        .children(between)
        .children(shown.iter().skip(1).map(drawn))
        .children(landing)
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
        Some(height) => match view.talk.times.get(&height).copied().flatten() {
            Some(time) => words::at_time(time),
            None => words::at_block(height),
        },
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

fn refused(opened: &Opened, k: &Kit) -> Option<Div> {
    opened.refused.clone().map(|why| {
        div()
            .px(space::MD)
            .py(space::XS)
            .bg(k.theme.warning_soft)
            .child(why)
    })
}

fn draft(view: &Pages, block: BlockId, opened: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let send =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.send_comment(block, cx));
    let keyed = cx.listener(move |view: &mut Pages, event: &KeyDownEvent, window, cx| {
        view.comment_key(block, event, window, cx)
    });
    let changed = cx.listener(move |view: &mut Pages, _: &view::wire::TextChange, _, cx| {
        view.comment_changed(block, cx)
    });
    let choices = view.comment_menu(block);
    let menu_open = !choices.is_empty();
    let hint = match block == pages::TITLE {
        true => words::PAGE_HINT,
        false => words::MENTION_HINT,
    };
    let bare = |key| view::wire::KeyClaim {
        key: view::wire::keyboard::Key::Named(key),
        modifiers: view::Modifiers::default(),
        command: false,
    };
    let claims = match (menu_open, view.touch) {
        (true, _) => mention_view::menu_claims(),
        (false, false) => vec![
            bare(view::wire::keyboard::Named::Enter),
            bare(view::wire::keyboard::Named::Escape),
        ],
        (false, true) => vec![bare(view::wire::keyboard::Named::Escape)],
    };
    let field = Textarea::new(draft_id(block), &opened.draft, words::COMMENT_ON)
        .placeholder(hint)
        .on_change(changed)
        .on_key(keyed)
        .claims(claims);
    let menu = menu_open.then(|| people(block, opened, &choices, cx, k));
    div()
        .id(id(block, "-draft"))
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
                .child(told(view, block, k))
                .child(
                    design::button(id(block, "-send"), words::COMMENT, &k.ladder, &theme, send)
                        .small()
                        .busy(!opened.can_send()),
                ),
        )
        .into_any_element()
}

fn told(view: &Pages, block: BlockId, k: &Kit) -> Stateful<Div> {
    let told = view.comment_told(block);
    let line = match told.is_empty() {
        true => words::TELLS_NO_ONE.to_owned(),
        false => words::tells(&told.join(", ")),
    };
    div()
        .id(id(block, "-told"))
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(design::text::SECONDARY)
        .text_color(k.theme.muted)
        .child(line)
}

fn people(
    block: BlockId,
    opened: &Opened,
    choices: &[MentionChoice],
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let active = opened.menu_active;
    let rows: Vec<mention_view::Item> = choices
        .iter()
        .enumerate()
        .map(|(index, choice)| {
            let pick = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                view.pick_for_comment(block, index, window, cx)
            });
            let click: mention_view::Click = Box::new(pick);
            mention_view::Item {
                id: id(block, &format!("-mention-{index}")),
                label: choice.shown().into(),
                hint: choice.hint.clone().map(Into::into),
                picture: choice.picture.clone(),
                selected: index == active,
                on_click: Some(click),
            }
        })
        .collect();
    div()
        .id(id(block, "-mentions"))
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
