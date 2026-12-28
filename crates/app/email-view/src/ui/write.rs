//! Where a letter is written: under its thread, or on a page of its own with whom it goes to.
use view::design;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::{Cx, Look, addresses, icon_button};
use crate::draft::Draft;
use crate::talk::{Talk, Whom};
use crate::{Email, words};

const ANSWER_TALL: Rems = design::rem(72.);
const LETTER_TALL: Rems = design::rem(240.);

fn files(draft: &Draft, look: &Look, cx: Cx) -> Option<Div> {
    let is_out = draft.out.is_some();
    let chips = draft.files.iter().enumerate().map(|(at, file)| {
        let leave_out = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.leave_file_out(at, cx);
        });
        let named = words::leave_out_named(&file.name);
        let size = design::byte_size(file.bytes.len() as u64);
        div()
            .id(SharedString::from(format!("put-{at}")))
            .flex()
            .items_center()
            .gap(design::space::XS)
            .pl(design::space::SM)
            .border_1()
            .border_color(look.theme.border)
            .child(format!("{} · {size}", file.name))
            .child(icon_button("leave-out", "x", named, look, leave_out).enabled(!is_out))
    });
    let chips: Vec<Stateful<Div>> = chips.collect();
    let row = div().flex().flex_wrap().gap(design::space::XS);
    (!chips.is_empty()).then(|| row.children(chips))
}

/// Whether an answer goes to the others on the mail as well, whom it names.
fn others(draft: &Draft, whom: &Whom, look: &Look, cx: Cx) -> Option<Stateful<Div>> {
    let Look { ladder, theme, .. } = look;
    let others = whom.others.clone();
    let named = words::answer_too(&design::listed(&addresses(&others)));
    let (goes, is_out) = (draft.goes_to(&others), draft.out.is_some());
    let has_others = !others.is_empty();
    let turn = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.turn_others(&others, cx);
    });
    has_others.then(|| {
        design::checkbox("email-others", named, goes, !is_out, ladder, theme, turn).max_w_full()
    })
}

fn goes_to(draft: &Draft, whom: &Whom) -> String {
    let mut to = addresses(&whom.to);
    if draft.goes_to(&whom.others) {
        to.extend(addresses(&whom.others));
    }
    words::to_whom(&design::listed(&to))
}

/// The text of a letter, the files that go with it, the button that sends it, and whom an answer
/// goes to.
fn text_and_send(
    draft: &Draft,
    whom: Option<&Whom>,
    (hint, tall): (String, Rems),
    look: &Look,
    cx: Cx,
) -> Div {
    let Look { ladder, theme, .. } = look;
    let (is_out, is_attaching) = (draft.out.is_some(), draft.attaching.is_some());
    let goes_to = whom.map(|whom| goes_to(draft, whom)).unwrap_or_default();
    let goes_to = design::quiet(goes_to, theme).flex_1().min_w_0();
    let text = Textarea::new("email-text", &draft.text, hint.clone())
        .placeholder(hint)
        .disabled(is_out);
    let text = design::field_box(text, ladder, theme).w_full().min_h(tall);
    let attach = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.attach_files(cx));
    let attach = icon_button(
        "email-attach",
        "paperclip",
        say!(attach_files),
        look,
        attach,
    )
    .enabled(!is_out)
    .busy(is_attaching);
    let send = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.send(cx));
    let says_nothing = draft.text.is_blank() && draft.files.is_empty();
    let send = design::button("email-send", say!(send), ladder, theme, send)
        .kind(design::Kind::Primary)
        .enabled(!says_nothing & !is_attaching)
        .busy(is_out);
    let refused = draft.refused.clone().map(|said| {
        let line = div()
            .id("email-send-refused")
            .text_color(theme.danger)
            .child(said);
        design::alerted(line)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(refused)
        .children(whom.and_then(|whom| others(draft, whom, look, cx)))
        .child(text)
        .children(files(draft, look, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(attach)
                .child(goes_to)
                .child(send),
        )
}

pub(super) fn answer(view: &Email, talk: &Talk, look: &Look, cx: Cx) -> Option<Div> {
    let draft = view.drafts.get(&view.route.path())?;
    let whom = talk.answers_whom(&view.at()?.address)?;
    let hint = words::answer(&whom.called);
    let written = text_and_send(draft, Some(&whom), (hint, ANSWER_TALL), look, cx);
    Some(
        div()
            .flex_none()
            .p(design::space::BLOCK)
            .border_t_1()
            .border_color(look.theme.border)
            .child(written),
    )
}

pub(super) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let at = view.at().filter(|at| view.reads(at));
    let draft = view.drafts.get(&view.route.path());
    let (Some(at), Some(draft)) = (at, draft) else {
        return super::list::not_yours_pane(view, look, cx);
    };
    let Look { ladder, theme, .. } = look;
    let is_out = draft.out.is_some();
    let to = Input::new("email-to", &draft.to, say!(to))
        .placeholder(words::TO_HINT)
        .disabled(is_out);
    let subject = Input::new("email-subject", &draft.subject, say!(subject)).disabled(is_out);
    let head = (!look.alone).then(|| design::heading("email-new-mail", say!(new_mail), 1, theme));
    let from = design::quiet(words::from_whom(&at.address), theme);
    div()
        .id("email-write")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(head)
        .child(from)
        .child(design::field(to, ladder, theme).label(say!(to)))
        .child(design::field(subject, ladder, theme).label(say!(subject)))
        .child(text_and_send(
            draft,
            None,
            (say!(what_to_say).to_owned(), LETTER_TALL),
            look,
            cx,
        ))
        .into_any_element()
}
