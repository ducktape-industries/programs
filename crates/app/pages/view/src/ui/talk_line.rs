//! The line under a page's title that shows what is said of the page as a whole (`crate::talk_line`),
//! and the button of Discussion, which says how much that is wherever the page is scrolled to.
use messaging_trait::{FirstLine, Gist};
use view::design::{self, IconButton, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::across::under_the_words;
use crate::talk_line::TalkLine;
use crate::{Cx, Kit, Pages, words};

pub(super) fn line(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let line = match view.talk_line()? {
        TalkLine::Empty => None,
        TalkLine::Asks => Some(asks(cx, k)),
        TalkLine::Said(gist) => Some(said(view, &gist, cx, k)),
    };
    let place = under_the_words(view, k)
        .id("pages-talk-place")
        .when(!k.ladder.touch, |place| place.pb(space::SM))
        .child(div().h(k.ladder.control).flex().children(line));
    Some(place.into_any_element())
}

fn asks(cx: Cx, k: &Kit) -> Stateful<Div> {
    let says = words::ASK_OR_SAY;
    opens_discussion(says.to_owned(), cx, k)
        .child(design::icon("message-square", k.ladder.icon_row).flex_none())
        .child(words_of_it(says.to_owned()))
}

fn said(view: &Pages, gist: &Gist, cx: Cx, k: &Kit) -> Stateful<Div> {
    let count = words::messages(gist.count);
    let newest = gist.newest.as_ref().and_then(|newest| quoted(view, newest));
    let label = match &newest {
        Some(newest) => format!("{count}, {newest}"),
        None => count.clone(),
    };
    let count = div()
        .flex_none()
        .whitespace_nowrap()
        .font_weight(FontWeight::MEDIUM)
        .text_color(k.theme.foreground)
        .child(count);
    opens_discussion(label, cx, k)
        .children(faces(view, gist, k))
        .child(count)
        .children(newest.map(words_of_it))
}

fn quoted(view: &Pages, newest: &FirstLine) -> Option<String> {
    let author = view.faces().names().member(&newest.author);
    (!newest.words.is_empty()).then(|| format!("{author}: {}", newest.words))
}

fn faces(view: &Pages, gist: &Gist, k: &Kit) -> Option<Div> {
    let side = match k.ladder.touch {
        true => k.ladder.avatar_inline,
        false => k.ladder.avatar,
    };
    let writers = gist.writers.iter().filter_map(|writer| writer.account());
    let faces = writers.map(|writer| {
        let face = design::face(view.faces().of(writer), side, &k.theme);
        div().flex_none().ml(-space::SM).child(face)
    });
    let faces: Vec<Div> = faces.collect();
    let group = div().flex_none().flex().items_center().pl(space::SM);
    (!faces.is_empty()).then(|| group.children(faces))
}

fn words_of_it(words: String) -> Div {
    div().min_w_0().truncate().child(words)
}

fn opens_discussion(label: String, cx: Cx, k: &Kit) -> Stateful<Div> {
    let open = cx.listener(|view: &mut Pages, event: &ClickEvent, window, cx| {
        view.open_talk(cx);
        super::keys_follow(view, event, window);
    });
    let lit = k.theme.foreground;
    let line = div().id("pages-talk");
    design::pressed(line, &k.ladder)
        .role(Role::Button)
        .focusable()
        .aria_label(label)
        .on_click(open)
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(k.ladder.body)
        .text_color(k.theme.muted)
        .when(!k.ladder.touch, |line| {
            line.hover(move |line| line.text_color(lit))
        })
}

pub(super) fn button<F>(view: &Pages, k: &Kit, press: F) -> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let messages = view.messages().filter(|count| *count > 0);
    let name = match messages {
        Some(count) => words::discussion_with(count),
        None => words::DISCUSSION.to_owned(),
    };
    let count = messages.map(|count| {
        div()
            .text_type(k.ladder.secondary)
            .child(words::counted(count))
    });
    let glyph = div()
        .flex()
        .items_center()
        .gap(space::XXS)
        .child(design::icon("messages-square", k.ladder.icon))
        .children(count);
    design::icon_button("pages-discussion", glyph, name, &k.ladder, &k.theme, press)
        .w_auto()
        .min_w(k.ladder.hit)
}
