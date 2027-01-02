//! Where a letter is written: under its thread, or on a page of its own with whom it goes to. Its words
//! and its pictures stand in one box, whom it goes to over them, and under them its files and what is
//! put in it.
use view::design::{self, IconButton};
use view::methods::Picked;
use view::prelude::*;
use view::wire::TextChange;
use view::wire::keyboard::KeyState;
use view::{Div, Rems, Stateful};
use writing_view::{FormatButton, OnPress};

use super::{Cx, Look, addresses, icon_button, picture_with, quiet};
use crate::body::{Field, Standing};
use crate::draft::{Draft, Weighs};
use crate::route::Route;
use crate::talk::{Talk, Whom};
use crate::writing::{self, FORMATS, Put};
use crate::{Email, words};

const ANSWER_TALL: Rems = design::rem(72.);
const LETTER_TALL: Rems = design::rem(240.);
const LETTER_KEEPS: Rems = design::rem(72.);
/// How much of the screen the words of an answer take before they scroll: the mail stands over them.
const ANSWER_MOST: f32 = 0.4;

/// What a letter's words are called, how tall they stand while they are few, and whether the letter
/// takes what is left of its page and scrolls in itself, what sends it always in sight.
struct Room {
    hint: String,
    tall: Rems,
    fills_the_page: bool,
}

fn grows<E: Styled>(held: E) -> E {
    held.flex_grow_1().flex_shrink_0()
}

fn field(draft: &Draft, field: &Field, room: &Room, look: &Look, cx: Cx) -> Stateful<Div> {
    let number = field.number();
    let heard = cx.listener(move |view: &mut Email, change: &TextChange, window, cx| {
        view.letter_hears(number, change, window, cx);
    });
    let keyed = cx.listener(move |view: &mut Email, event: &KeyDownEvent, window, cx| {
        view.letter_keyed(number, &KeyState::from(&event.keystroke), window, cx);
    });
    let came = cx.listener(move |view: &mut Email, is_within: &bool, _, cx| {
        if *is_within {
            view.caret_comes_to(number, cx);
        }
    });
    let (anywhere, edges) = writing::claims(&draft.text, number, cx);
    let placeholder = match draft.text.has_pictures() {
        true => String::new(),
        false => room.hint.clone(),
    };
    let area = writing_view::area(field.id(), &field.words, room.hint.clone())
        .placeholder(placeholder)
        .disabled(draft.out.is_some())
        .text_type(look.ladder.body)
        .min_h(room.tall)
        .claims(anywhere)
        .on_change(heard)
        .on_key(keyed);
    let area = (edges.into_iter()).fold(area, |area, (edge, claim)| area.claim_at(edge, claim));
    let words = div()
        .id(ElementId::Name(format!("email-words-{number}").into()))
        .on_focus_within(came);
    match room.fills_the_page {
        true => grows(words).flex().flex_col().child(grows(area)),
        false => words.child(area),
    }
}

fn picture(at: usize, standing: &Standing, is_out: bool, look: &Look, cx: Cx) -> Div {
    let leave_out = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
        view.leave_picture_out(at, window, cx);
    });
    let (id, named) = (format!("leave-picture-{at}"), &standing.file.name);
    let leave_out = icon_button(id, "x", words::leave_out_named(named), look, leave_out);
    let drawn = (
        format!("put-picture-{at}"),
        standing.words.as_str(),
        &standing.picture,
    );
    picture_with(drawn, leave_out.enabled(!is_out), look)
}

fn said(draft: &Draft, room: &Room, look: &Look, cx: Cx) -> Div {
    let line = Room {
        hint: room.hint.clone(),
        tall: look.ladder.control,
        fills_the_page: false,
    };
    let first = match draft.text.has_pictures() {
        true => &line,
        false => room,
    };
    let is_out = draft.out.is_some();
    let mut said = div().flex().flex_col().gap(design::space::XS);
    said = said.child(field(draft, draft.text.first(), first, look, cx));
    for (at, (standing, after)) in draft.text.under().iter().enumerate() {
        said = said
            .child(picture(at, standing, is_out, look, cx))
            .child(field(draft, after, &line, look, cx));
    }
    said
}

/// A file of the letter, with the control that leaves it out.
fn chip<F>(at: (&str, usize), said: String, leave_out: IconButton<F>, look: &Look) -> Stateful<Div>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let (kind, at) = at;
    div()
        .id(SharedString::from(format!("{kind}-{at}")))
        .flex()
        .items_center()
        .gap(design::space::XS)
        .pl(design::space::SM)
        .border_1()
        .border_color(look.theme.border)
        .child(said)
        .child(leave_out)
}

fn files(draft: &Draft, look: &Look, cx: Cx) -> Option<Div> {
    let is_out = draft.out.is_some();
    let held = draft.files.iter().enumerate().map(|(at, file)| {
        let leave_out = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.leave_file_out(at, cx);
        });
        let named = words::leave_out_named(&file.name);
        let leave_out = icon_button("leave-out", "x", named, look, leave_out).enabled(!is_out);
        let size = design::byte_size(file.bytes.len() as u64);
        let said = format!("{} · {size}", file.name);
        chip(("put", at), said, leave_out, look)
    });
    let missing = draft.missing.iter().enumerate().map(|(at, name)| {
        let leave_out = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.leave_missing_out(at, cx);
        });
        let named = words::leave_out_named(name);
        let leave_out = icon_button("leave-out", "x", named, look, leave_out).enabled(!is_out);
        let chip = chip(("missing", at), words::put_in_again(name), leave_out, look);
        chip.text_color(look.theme.danger)
    });
    let chips: Vec<Stateful<Div>> = held.chain(missing).collect();
    let row = div().flex().flex_wrap().gap(design::space::XS);
    (!chips.is_empty()).then(|| row.children(chips))
}

fn weight(draft: &Draft, look: &Look) -> Option<AnyElement> {
    match draft.weighs() {
        Weighs::Little => None,
        Weighs::RoomFor(size) => Some(quiet(words::room_for(&size), look).into_any_element()),
        Weighs::TooMuch(size) => {
            let line = div()
                .id("email-too-large")
                .text_color(look.theme.danger)
                .child(words::too_large_by(&size));
            Some(design::alerted(line).into_any_element())
        }
    }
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

fn formats(draft: &Draft, look: &Look, cx: Cx) -> Stateful<Div> {
    let stands_in = draft.text.at().words.formats();
    let is_out = draft.out.is_some();
    let buttons = FORMATS.map(|format| {
        let press = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
            view.format(format, window, cx);
        });
        FormatButton {
            id: ElementId::Name(format!("email-format-{}", format.tag()).into()),
            format,
            is_pressed: stands_in.contains(&format),
            ladder: look.ladder,
            on_click: (!is_out).then(|| Box::new(press) as OnPress),
        }
    });
    div()
        .id("email-formats")
        .role(Role::Toolbar)
        .aria_label(say!(format))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::HAIR)
        .children(buttons)
}

/// What is put in the letter and what sends it; under a finger its formats wait behind one control.
fn controls(draft: &Draft, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let (is_out, takes_files_in) = (draft.out.is_some(), draft.takes_files_in());
    let attach = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
        view.pick_files(Put::UnderThem, cx);
    });
    let attach = icon_button(
        "email-attach",
        "paperclip",
        say!(attach_files),
        look,
        attach,
    )
    .enabled(!is_out)
    .busy(takes_files_in);
    let picture = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
        view.pick_files(Put::InTheWords, cx);
    });
    let picture = icon_button("email-picture", "image", say!(add_picture), look, picture)
        .enabled(!is_out & !takes_files_in);
    let turn = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.turn_formats(cx));
    let turn = icon_button("email-show-formats", "type", say!(format), look, turn)
        .enabled(!is_out)
        .opened(draft.shows_formats);
    let send = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.send(cx));
    let sleeps = draft.says_nothing() | (!is_out & draft.waits());
    let send = design::button("email-send", say!(send), ladder, theme, send)
        .kind(design::Kind::Primary)
        .enabled(!sleeps)
        .busy(is_out);
    let put = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .child(attach)
        .child(picture);
    let put = match ladder.touch {
        true => put.child(turn),
        false => put
            .child(div().w(px(1.)).h(ladder.icon).bg(theme.border))
            .child(formats(draft, look, cx)),
    };
    let shows_formats = ladder.touch & draft.shows_formats;
    let shown = shows_formats.then(|| formats(draft, look, cx));
    let row = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(put)
        .child(div().flex_none().child(send));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .border_t_1()
        .border_color(theme.border)
        .children(shown)
        .child(row)
}

fn goes(draft: &Draft, whom: &Whom, from: &str, look: &Look, cx: Cx) -> Div {
    let line = div()
        .flex()
        .flex_wrap()
        .justify_between()
        .gap(design::space::SM)
        .child(quiet(goes_to(draft, whom), look).min_w_0())
        .child(quiet(words::from_whom(from), look).min_w_0().truncate());
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(line)
        .children(others(draft, whom, look, cx))
}

/// The box a letter is written in; an answer's says whom it goes to, and scrolls under its thread.
fn letter(draft: &Draft, answers: Option<(&Whom, &str)>, room: &Room, look: &Look, cx: Cx) -> Div {
    let theme = look.theme;
    let refused = draft.refused.clone().map(|said| {
        let line = div()
            .id("email-send-refused")
            .text_color(theme.danger)
            .child(said);
        design::alerted(line)
    });
    let said = div().id("email-says").overflow_y_scroll();
    let words = self::said(draft, room, look, cx);
    let said = match (answers.is_some(), room.fills_the_page) {
        (true, _) => fitted(said.child(words), |screen, style| {
            style.max_h(screen.height * ANSWER_MOST)
        })
        .into_any_element(),
        (false, true) => grows(said)
            .flex_basis(LETTER_KEEPS)
            .flex()
            .flex_col()
            .child(grows(words))
            .into_any_element(),
        (false, false) => said.child(words).into_any_element(),
    };
    let letter = div()
        .id("email-letter")
        .role(Role::Group)
        .aria_label(room.hint.clone())
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.faint)
        .bg(theme.background)
        .children(answers.map(|(whom, from)| goes(draft, whom, from, look, cx)))
        .child(said)
        .children(files(draft, look, cx))
        .children(weight(draft, look))
        .child(controls(draft, look, cx));
    let letter = design::field_focus_within(letter, &theme, |lit| lit);
    let dropped = cx.listener(|view: &mut Email, files: &Vec<Picked>, _, cx| {
        view.dropped(files.clone(), cx);
    });
    let letter = letter
        .on_file_drop(dropped)
        .file_drag_over(move |style| style.border_color(theme.primary).bg(theme.accent_soft));
    let (whole, letter) = match room.fills_the_page {
        true => (grows(div()), grows(letter)),
        false => (div().flex_none(), letter),
    };
    whole
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(refused)
        .child(letter)
}

pub(super) fn answer(view: &Email, talk: &Talk, look: &Look, cx: Cx) -> Option<Div> {
    let draft = view.drafts.get(&view.route.letter())?;
    let from = &view.at()?.address;
    let whom = talk.answers_whom(from)?;
    let room = Room {
        hint: words::answer(&whom.called),
        tall: ANSWER_TALL,
        fills_the_page: false,
    };
    let written = letter(draft, Some((&whom, from)), &room, look, cx);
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
    let draft = view.drafts.get(&view.route.letter());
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
    let from = match view.route {
        Route::Write(_, None) if !is_out => super::inboxes::from(view, &at.address, look, cx),
        _ => quiet(words::from_whom(&at.address), look).into_any_element(),
    };
    let room = Room {
        hint: say!(what_to_say).to_owned(),
        tall: match ladder.touch {
            true => LETTER_KEEPS,
            false => LETTER_TALL,
        },
        fills_the_page: ladder.touch,
    };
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
        .child(letter(draft, None, &room, look, cx))
        .into_any_element()
}
