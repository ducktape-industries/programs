//! A link's own controls: the bar its address is typed in, which stands where the marks' bar stood,
//! and the chip over the link the caret stands in. It opens and copies links in paragraphs and cells;
//! a marked link in a paragraph can also be changed or taken off.
use pages_contract::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::wire::keyboard::Named;
use view::{Div, Rems, Stateful};

use crate::find::Place;
use crate::keys::bare;
use crate::linking::FIELD;
use crate::{Cx, Kit, Pages, words};

const BAR_W: Rems = design::rem(340.);
const COPY: &str = "pages-link-copy";

pub(super) fn bar(view: &Pages, cx: Cx, k: &Kit) -> Option<Stateful<Div>> {
    let (theme, ladder) = (k.theme, &k.ladder);
    let open = view.open_page.linking.as_ref()?;
    let row = open.row;
    let changed = cx.listener(|view: &mut Pages, _: &view::wire::TextChange, _, cx| {
        view.open_page.focus.lets_go();
        cx.notify();
    });
    let keys = cx.listener(|view: &mut Pages, event: &KeyDownEvent, window, cx| {
        match event.keystroke.key.as_str() {
            "enter" => view.submit_link(window, cx),
            "escape" => view.close_link(window, cx),
            _ => {}
        }
    });
    let field = design::field_box(
        view::Input::new(FIELD, &open.address, words::LINK_ADDRESS),
        ladder,
        &theme,
    )
    .placeholder(words::LINK_ADDRESS)
    .claims([bare(Named::Enter), bare(Named::Escape)])
    .on_key(keys)
    .on_change(changed);
    let set = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.submit_link(window, cx);
    });
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.close_link(window, cx);
    });
    let bar = div()
        .id("pages-linking")
        .flex()
        .items_center()
        .gap(space::XS)
        .p(space::XS)
        .consumes_keys(crate::undo::keys())
        .role(Role::Group)
        .aria_label(words::LINK)
        .child(design::beside(field))
        .child(
            design::button("pages-link-set", words::LINK, ladder, &theme, set)
                .small()
                .enabled(open.leads().is_some()),
        )
        .children(open.stands.then(|| unlink("pages-link-remove", row, cx, k)))
        .child(design::icon_button(
            "pages-link-close",
            design::icon("x", ladder.icon),
            words::CLOSE,
            ladder,
            &theme,
            close,
        ));
    Some(bar)
}

pub(super) fn floating(view: &Pages, cx: Cx, k: &Kit) -> Option<Stateful<Div>> {
    Some(raised(bar(view, cx, k)?, k).w(BAR_W))
}

pub(super) fn raised(bar: Stateful<Div>, k: &Kit) -> Stateful<Div> {
    bar.bg(k.theme.surface_raised)
        .border_1()
        .border_color(k.theme.border)
        .shadow_md()
        .occlude()
}

fn unlink(id: &'static str, row: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    let press = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.set_link(row, None, window, cx);
    });
    design::icon_button(
        id,
        design::icon("unlink", k.ladder.icon),
        words::UNLINK,
        &k.ladder,
        &k.theme,
        press,
    )
    .into_any_element()
}

pub(super) fn chip(view: &Pages, at: Place, leads: &str, cx: Cx, k: &Kit) -> Stateful<Div> {
    let (theme, ladder) = (k.theme, &k.ladder);
    let shown = view.labels.shown(leads);
    let (to, copied) = (leads.to_owned(), leads.to_owned());
    let follow =
        cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.follow(to.clone(), cx));
    let copy = cx.listener(move |view: &mut Pages, event: &ClickEvent, window, cx| {
        design::copies(copied.clone(), COPY, |view| &mut view.open_page.answers, cx);
        view.goes_on_writing(event, window);
    });
    let opens = div()
        .id("pages-link-chip")
        .min_w_0()
        .min_h(ladder.hit)
        .px(space::XS)
        .flex()
        .items_center()
        .gap(space::XS)
        .role(Role::Button)
        .focusable()
        .on_click(follow)
        .resource(view.leads_to(leads))
        .aria_label(words::opens(&shown))
        .child(design::icon("arrow-up-right", ladder.icon_row).text_color(theme.link))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.link)
                .child(shown),
        );
    let answer = view.open_page.answers.of(COPY, cx);
    let bar = div()
        .id("pages-link")
        .max_w(BAR_W)
        .flex()
        .items_center()
        .px(space::XXS)
        .child(opens)
        .child(design::icon_button(
            COPY,
            design::done_icon("copy", words::COPIED, answer, ladder.icon, &theme),
            words::COPY_LINK,
            ladder,
            &theme,
            copy,
        ));
    let Place::Block(row) = at else {
        return raised(bar, k);
    };
    let worded = view.doc.as_ref().and_then(|doc| doc.row(row));
    let is_marked = worded.is_some_and(|row| row.block.inline.is_marked_to(leads));
    let bar = bar
        .children(is_marked.then(|| {
            let change = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
                view.link_words(row, window, cx);
            });
            design::icon_button(
                "pages-link-change",
                design::icon("pencil", ladder.icon),
                words::CHANGE_LINK,
                ladder,
                &theme,
                change,
            )
        }))
        .children(is_marked.then(|| unlink("pages-link-unlink", row, cx, k)));
    raised(bar, k)
}
