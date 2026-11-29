//! A block's discussion, a box across the page right under its block: its notes drawn as chat
//! messages with their mentions, a note still landing, the field to add one with the shared @
//! picker, its link and Resolve.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Style};
use std::ops::Range;
use view::design::{self, rem, space};
use view::prelude::*;

use view::{Div, FontWeight, HighlightStyle, InteractiveText, Stateful, StyledText, Textarea};

use crate::{Cx, Kit, Opened, Pages, words};

pub(crate) const GUTTER: f32 = 12.;
pub(crate) const TALL: f64 = 440.;

pub(crate) fn draft_id(block: BlockId) -> ElementId {
    ElementId::Name(format!("pages-comment-draft-{block}").into())
}

fn id(block: BlockId, part: &str) -> ElementId {
    ElementId::Name(format!("pages-talk-{block}{part}").into())
}

pub(crate) enum Stamp {
    Sending,
    Landed { height: u64, time: Option<u64> },
}

pub(crate) struct Message<'a> {
    pub(crate) key: String,
    pub(crate) by: u64,
    pub(crate) stamp: Stamp,
    pub(crate) text: &'a str,
    pub(crate) marks: &'a [Marked],
}

impl<'a> Message<'a> {
    pub(crate) fn of(key: String, note: &'a Note) -> Self {
        Self {
            key,
            by: note.by,
            stamp: Stamp::Landed {
                height: note.height,
                time: note.time,
            },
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

fn notes(view: &Pages, block: BlockId, opened: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let notes = opened.notes.ready().cloned().unwrap_or_default();
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.resolved);
    let me = view.me.unwrap_or_default();
    let mut keys: Vec<String> = (0..notes.len())
        .map(|at| format!("pages-talk-{block}-note-{at}"))
        .collect();
    let mut rows: Vec<Option<AnyElement>> = (notes.iter().zip(&keys))
        .map(|(note, key)| {
            let said = message(view, Message::of(key.clone(), note), None, None, cx, k);
            Some(note_row(key, said, resolved))
        })
        .collect();
    if let Some(pending) = &opened.pending {
        let key = format!("pages-talk-{block}-sending");
        let sending = Message {
            key: key.clone(),
            by: me,
            stamp: Stamp::Sending,
            text: &pending.text,
            marks: &pending.marks,
        };
        let said = message(view, sending, None, None, cx, k).opacity(0.6);
        rows.push(Some(note_row(&key, said, resolved)));
        keys.push(key);
    }
    let state = opened.feed.rows(&keys);
    list(id(block, "-list"), state, move |at, _, _| {
        (rows.get_mut(at).and_then(Option::take)).unwrap_or_else(|| div().into_any_element())
    })
    .with_sizing_behavior(ListSizingBehavior::Infer)
    .flex_1()
    .min_h_0()
    .into_any_element()
}

fn note_row(key: &str, said: Div, resolved: bool) -> AnyElement {
    div()
        .id(ElementId::Name(key.to_owned().into()))
        .px(space::MD)
        .py(space::SM)
        .when(resolved, |row| row.opacity(0.6))
        .child(said)
        .into_any_element()
}

pub(crate) fn message(
    view: &Pages,
    said: Message,
    above: Option<AnyElement>,
    below: Option<AnyElement>,
    cx: Cx,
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
    let when = match said.stamp {
        Stamp::Landed {
            height,
            time: Some(time),
        } => words::at_time_on_block(time, height),
        Stamp::Landed { height, time: None } => words::at_block(height),
        Stamp::Sending => words::SENDING.to_owned(),
    };
    let id = ElementId::Name(format!("{}-text", said.key).into());
    let text = said_text(id, said.text, said.marks, &view.labels, cx, k);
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

pub(crate) fn note_links(text: &str, marks: &[Marked]) -> Vec<(Range<usize>, String)> {
    let span = |marked: &Marked| marked.start as usize..marked.end as usize;
    let marked = (marks.iter()).filter_map(|marked| match &marked.style {
        Style::Link(url) => Some((span(marked), url.clone())),
        _ => None,
    });
    let bare = (crate::inline::bare_links(text).into_iter())
        .map(|link| (link.clone(), text[link].to_owned()));
    let mut found: Vec<(Range<usize>, String)> = marked.chain(bare).collect();
    found.sort_by_key(|(range, _)| range.start);
    let mentions: Vec<Range<usize>> = (marks.iter())
        .filter(|marked| matches!(marked.style, Style::Mention(_)))
        .map(span)
        .collect();
    let meets = |a: &Range<usize>, b: &Range<usize>| (a.start < b.end) & (b.start < a.end);
    let mut kept: Vec<(Range<usize>, String)> = Vec::new();
    for (range, url) in found {
        let on_a_mention = mentions.iter().any(|mention| meets(mention, &range));
        let on_a_link = kept.iter().any(|(held, _)| meets(held, &range));
        if !(on_a_mention | on_a_link) {
            kept.push((range, url));
        }
    }
    kept
}

/// A note's text as drawn: each bare link written as its label, and where each link now sits.
pub(crate) struct Labelled {
    pub(crate) text: String,
    pub(crate) links: Vec<(Range<usize>, String)>,
    ends: Vec<(usize, usize)>,
}

impl Labelled {
    pub(crate) fn moved(&self, at: usize) -> usize {
        match self.ends.iter().rev().find(|(end, _)| *end <= at) {
            Some((end, drawn_end)) => drawn_end + (at - end),
            None => at,
        }
    }
}

pub(crate) fn labelled<'a>(
    text: &str,
    links: &[(Range<usize>, String)],
    label: impl Fn(&str) -> Option<&'a str>,
) -> Labelled {
    let mut drawn = Labelled {
        text: String::with_capacity(text.len()),
        links: Vec::new(),
        ends: Vec::new(),
    };
    let mut at = 0;
    for (range, url) in links {
        drawn.text.push_str(&text[at..range.start]);
        let start = drawn.text.len();
        let written = &text[range.clone()];
        let is_bare = written == url;
        let shown = is_bare.then(|| label(url)).flatten();
        drawn.text.push_str(shown.unwrap_or(written));
        drawn.links.push((start..drawn.text.len(), url.clone()));
        drawn.ends.push((range.end, drawn.text.len()));
        at = range.end;
    }
    drawn.text.push_str(&text[at..]);
    drawn
}

fn said_text(
    id: ElementId,
    text: &str,
    marks: &[Marked],
    labels: &view::labels::Labels,
    cx: Cx,
    k: &Kit,
) -> InteractiveText {
    let mention = mention_view::mention_style(&k.theme);
    let link = HighlightStyle {
        color: Some(k.theme.link),
        ..Default::default()
    };
    let drawn = labelled(text, &note_links(text, marks), |url| labels.label(url));
    let mentions = (marks.iter())
        .filter(|marked| matches!(marked.style, Style::Mention(_)))
        .map(|marked| {
            let start = drawn.moved(marked.start as usize);
            (start..drawn.moved(marked.end as usize), mention)
        });
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = mentions
        .chain(drawn.links.iter().map(|(range, _)| (range.clone(), link)))
        .collect();
    highlights.sort_by_key(|(range, _)| range.start);
    let ranges = drawn.links.iter().map(|(range, _)| range.clone()).collect();
    let urls: Vec<String> = drawn.links.iter().map(|(_, url)| url.clone()).collect();
    let open = cx.processor(move |view: &mut Pages, at: usize, _, cx| {
        if let Some(url) = urls.get(at) {
            view.follow(url.clone(), cx);
        }
    });
    let styled = StyledText::new(drawn.text).with_highlights(highlights);
    InteractiveText::new(id, styled).on_click(ranges, open)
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

#[cfg(test)]
mod tests {
    use pages::{Marked, Style};

    #[test]
    fn a_notes_links_are_its_link_marks_and_its_bare_links_but_never_a_mention() {
        let text = "ask <@15> at duck://d/@o/pages/4 or see https://x.y.";
        let mention = Marked {
            start: 4,
            end: 9,
            style: Style::Mention("<@15>".into()),
        };
        let found = super::note_links(text, &[mention]);
        let words: Vec<&str> = found
            .iter()
            .map(|(range, _)| &text[range.clone()])
            .collect();
        assert_eq!(words, ["duck://d/@o/pages/4", "https://x.y"]);
        let marked = Marked {
            start: 0,
            end: 3,
            style: Style::Link("duck://d/@o/pages/9".into()),
        };
        let found = super::note_links("see it", &[marked]);
        assert_eq!(found, [(0..3, "duck://d/@o/pages/9".to_owned())]);
    }

    fn answered<T>(items: Vec<T>) -> pages::PageResponse<T> {
        pages::PageResponse {
            height: 3,
            items,
            next: None,
        }
    }

    fn note(n: u64, text: &str) -> pages::Note {
        pages::Note {
            n,
            by: 21,
            height: 2,
            time: None,
            text: text.to_owned(),
            marks: Vec::new(),
        }
    }

    fn tree() -> crate::sync::Tree {
        let block = |id, kind, text: &str, pos| pages::Block {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        crate::sync::Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, "asked about", 2),
        ])
    }

    #[test]
    fn a_box_stands_at_its_last_note_and_follows_the_notes_that_land_while_it_is_open() {
        use pages::{Query, Reply};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use view::wire::list::{ListAlignment, ListSizingBehavior};
        use view::wire::{Node, WidgetCommand};
        let mut cx = view::testing::TestAppContext::new();
        let host = cx.host();
        let said = Arc::new(AtomicUsize::new(2));
        let heard = said.clone();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Threads { .. } => {
                let threaded = pages::Threaded {
                    thread: pages::Thread {
                        thread: 1,
                        block: 5,
                        by: 21,
                        height: 2,
                        notes: 2,
                    },
                    resolved: false,
                    opening: note(1, "why"),
                };
                Ok(Reply::Threads(answered(vec![threaded])))
            }
            Query::Notes { .. } => {
                let texts = ["why", "because", "and so"];
                let notes = (texts.iter().enumerate())
                    .take(heard.load(Ordering::SeqCst))
                    .map(|(at, text)| note(at as u64 + 1, text))
                    .collect();
                Ok(Reply::Notes(answered(notes)))
            }
            _ => Err(view::host::malformed("not asked in this test".to_owned())),
        });
        let pages = cx.open::<crate::Pages>();
        cx.simulate_resize(2000., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            let synced = crate::sync::Sync::of(1, 0, tree());
            let page = pages::Page {
                id: 1,
                place: pages::Place::Shared,
                parent: None,
                by: 15,
                made: 0,
                seq: 0,
            };
            view.doc = Some(crate::doc::Doc::of(page, synced, 100));
            cx.notify();
        });
        cx.run_until_parked();
        let snaps = || {
            (host.requests::<view::methods::HostWidget>().into_iter())
                .filter(|command| matches!(command, WidgetCommand::SnapEnd { .. }))
                .count()
        };
        let notes_list = |cx: &view::testing::TestAppContext| match cx.find("pages-talk-5-list") {
            Some(Node::List {
                item_count,
                alignment,
                following_tail,
                sizing,
                ..
            }) => (*item_count, *alignment, *following_tail, *sizing),
            other => panic!("the box's notes are a list, got {other:?}"),
        };
        let at_the_tail = |count| {
            (
                count,
                ListAlignment::Bottom,
                true,
                ListSizingBehavior::Infer,
            )
        };
        cx.update(&pages, |view, _, cx| view.open_box(5, cx));
        cx.run_until_parked();
        assert_eq!(notes_list(&cx), at_the_tail(2));
        assert!(cx.find("pages-talk-5-note-1-text").is_some());
        assert!(cx.find("pages-talk-5-note-2-text").is_none());
        said.store(3, Ordering::SeqCst);
        cx.update(&pages, |view, _, cx| view.read_threads(cx));
        cx.run_until_parked();
        assert_eq!(notes_list(&cx), at_the_tail(3));
        assert!(cx.find("pages-talk-5-note-2-text").is_some());
        assert_eq!(snaps(), 0);
    }
}

#[cfg(test)]
mod labelled_tests {
    use super::*;

    #[test]
    fn a_bare_link_reads_as_its_label_and_a_named_link_keeps_its_words() {
        let page = "duck://duckpond-725bcad1/@ducktape-industries/pages/7";
        let text = format!("see {page} and docs");
        let end = 4 + page.len();
        let named = (text.len() - 4)..text.len();
        let links = vec![
            (4..end, page.to_owned()),
            (named, "duck://duckpond-725bcad1/files/a".to_owned()),
        ];
        let drawn = labelled(&text, &links, |url| (url == page).then_some("Roadmap"));
        assert_eq!(drawn.text, "see Roadmap and docs");
        assert_eq!(drawn.links[0].0, 4..11);
        assert_eq!(&drawn.text[drawn.links[1].0.clone()], "docs");
        assert_eq!(drawn.moved(end + 1), 12);
        let unlabelled = labelled(&text, &links, |_| None);
        assert_eq!(unlabelled.text, text);
    }
}
