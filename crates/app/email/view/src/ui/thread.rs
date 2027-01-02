//! The open thread: each of its mails, folded to a line or opened in full, how far each letter got,
//! and the box an answer is written in.
use email_contract::{Mail, MailId, Person, Sender, Standing, Way};
use email_sealed::{Held, also_sent_to};
use markdown::OnLink;
use proof_view::ENCRYPTION_DETAILS;
use view::design::placeholder::{Lead, ROWS};
use view::design::{self, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use super::{
    Cx, Look, coming, framed, holds_a_control, icon_button, picture_drawn, picture_with, quiet,
    refused, verb, write,
};
use crate::opens::{Opened, Picture, Stretch};
use crate::route::Route;
use crate::talk::{Body, Talk};
use crate::{Email, words};

/// What a person outside is called: by the name they write, else by their address.
pub(crate) fn called(person: &Person) -> String {
    match person.name.is_empty() {
        true => person.address.clone(),
        false => person.name.clone(),
    }
}

pub(crate) fn addresses(people: &[Person]) -> Vec<String> {
    people.iter().map(|person| person.address.clone()).collect()
}

/// The person outside a mail came from or went to.
fn outside(talk: &Talk, mail: &Mail) -> Option<String> {
    let envelope = talk.envelope(mail.id)?;
    match mail.way {
        Way::In => Some(called(&envelope.from)),
        Way::Out { .. } => envelope.to.first().map(called),
    }
}

pub(super) fn title(view: &Email) -> String {
    let talk = view.talk.as_ref().map(Entity::get);
    let outside = talk.as_ref().and_then(|talk| {
        let mail = talk.thread()?.answered()?;
        outside(talk, mail)
    });
    outside.unwrap_or_else(|| say!(email).to_owned())
}

pub(super) fn controls(view: &Email, look: &Look, cx: Cx) -> Vec<AnyElement> {
    let Some(entity) = &view.talk else {
        return Vec::new();
    };
    let talk = entity.get();
    let Some(held) = talk.thread() else {
        return Vec::new();
    };
    let (thread, archived) = (talk.thread, held.thread.archived);
    let archive = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.archive(thread, !archived, cx);
    });
    let (glyph, said) = match archived {
        true => ("inbox", say!(move_to_inbox)),
        false => ("archive", say!(archive)),
    };
    let archive = icon_button("email-to-archive", glyph, said, look, archive)
        .enabled(view.out.is_none())
        .into_any_element();
    let asked = entity.clone();
    let delete = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        asked.update(cx, |talk, cx| talk.asks_to_delete(true, cx));
    };
    let delete = icon_button("email-delete", "trash", say!(delete), look, delete);
    let delete = delete.into_any_element();
    let show = super::show::control(view, look, cx);
    show.into_iter().chain([archive, delete]).collect()
}

pub(super) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Some(entity) = &view.talk else {
        return super::list::not_yours_pane(view, look, cx);
    };
    let talk = entity.get();
    if let Some(refusal) = talk.held.failed() {
        let again = entity.clone();
        let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            again.update(cx, |talk, cx| talk.read(cx));
        };
        let unread = refused(
            "email-thread",
            say!(this_mail_did_not_read),
            refusal,
            look,
            again,
        );
        return unread.into_any_element();
    }
    let may_open_yet = view.may_open_yet(&talk);
    let Some(held) = talk.held.ready().filter(|_| !may_open_yet) else {
        let thread = coming("email-thread-reading", look).names(Lead::Nothing, 1);
        let thread = thread.names(Lead::Face, 1).said(ROWS);
        return thread.build().into_any_element();
    };
    let Some(held) = held.as_ref().filter(|it| it.thread.mailbox == talk.mailbox) else {
        let gone = super::empty(
            "email-gone",
            say!(this_mail_is_gone),
            say!(someone_who_reads_this_address),
            look,
        );
        return gone.into_any_element();
    };
    let subject = held.mails.first().and_then(|mail| talk.envelope(mail.id));
    let subject = subject.map(|envelope| envelope.subject.clone());
    let subject = subject.filter(|subject| !subject.is_empty());
    let subject = subject.unwrap_or_else(|| say!(no_subject).to_owned());
    let head = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::SM)
        .min_h(look.ladder.header)
        .px(design::space::BLOCK)
        .child(div().flex_1().min_w_0().child(design::heading(
            "email-subject",
            subject,
            1,
            &look.theme,
        )))
        .when(!look.alone, |head| {
            head.py(design::space::SM)
                .border_b_1()
                .border_color(look.theme.border)
                .children(address_of(view, look, cx))
                .children(controls(view, look, cx))
        });
    let mails = held.mails.iter();
    let mails = mails.map(|mail| mail_drawn(view, (entity, &talk, held), mail, look, cx));
    let mails: Vec<Stateful<Div>> = mails.collect();
    div()
        .id("email-thread")
        .size_full()
        .flex()
        .flex_col()
        .child(head)
        .children(
            talk.asks_to_delete
                .then(|| delete_ask(view, entity, look, cx)),
        )
        .child(
            div()
                .id("email-mails")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&talk.scroll)
                .children(mails),
        )
        .children(write::answer(view, &talk, look, cx))
        .into_any_element()
}

/// The address the open mail came to, which leads to who reads it.
fn address_of(view: &Email, look: &Look, cx: Cx) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let at = view.at()?;
    let mailbox = at.id;
    let details = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.go(Route::People(mailbox), cx);
    });
    let said = design::heard([at.address.clone(), say!(address_details).to_owned()]);
    if !look.head_has_room {
        let icon = icon_button("email-thread-address", "users", said, look, details);
        return Some(icon.into_any_element());
    }
    let address = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.secondary)
        .child(at.address.clone());
    let row = div()
        .id("email-thread-address")
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(details)
        .flex_shrink(1.)
        .min_w_0()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_color(theme.muted)
        .child(design::icon("users", ladder.icon_row).flex_none())
        .child(address);
    Some(design::pressed(row, ladder).into_any_element())
}

fn delete_ask(view: &Email, entity: &Entity<Talk>, look: &Look, cx: Cx) -> Div {
    let thread = entity.get().thread;
    let delete = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.delete(thread, cx);
    });
    let left = entity.clone();
    let leave = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        left.update(cx, |talk, cx| talk.asks_to_delete(false, cx));
    };
    let busy = view.out.is_some();
    let Look { ladder, theme, .. } = look;
    let delete = design::button("email-delete-yes", say!(delete), ladder, theme, delete)
        .kind(design::Kind::Danger)
        .busy(busy);
    let leave = design::button("email-delete-no", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let card = framed(
        "email-delete-ask",
        say!(delete_this_mail_for_everyone),
        look,
    )
    .child(quiet(say!(whole_thread_goes_for_everyone), look))
    .child(verb(look).child(delete).child(leave));
    div().flex_none().p(design::space::BLOCK).child(card)
}

/// The day and the clock a mail was kept at, today's by the clock alone.
fn when(now: u64, then: u64) -> String {
    let (day, clock) = (design::day(then), design::clock(then));
    match day == design::day(now) {
        true => clock,
        false => format!("{day}, {clock}"),
    }
}

type InThread<'a> = (&'a Entity<Talk>, &'a Talk, &'a Held);

fn mail_drawn(
    view: &Email,
    (entity, talk, held): InThread,
    mail: &Mail,
    look: &Look,
    cx: Cx,
) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let id = mail.id;
    let is_unfolded = talk.is_unfolded(id);
    let envelope = talk.envelope(id);
    let from = envelope.map(|envelope| called(&envelope.from));
    let from = from.unwrap_or_else(|| say!(sealed_mail).to_owned());
    let (who, face, caption) = match mail.way {
        Way::In => {
            let face = design::initialed(&from, ladder.avatar_inline, theme);
            let address = envelope.map(|envelope| envelope.from.address.clone());
            let address = address.filter(|address| *address != from);
            (from, face, address.unwrap_or_default())
        }
        Way::Out { by, .. } => {
            let face = view.accounts.faces().of(by);
            let face = design::face(face, ladder.avatar_inline, theme);
            let to = envelope.map(|envelope| &envelope.to).into_iter().flatten();
            let to: Vec<String> = to.map(called).collect();
            let who = words::as_address(&view.named(by), &from);
            (who, face, words::to_whom(&design::listed(&to)))
        }
    };
    let caption = match (is_unfolded, envelope) {
        (true, _) | (_, None) => caption,
        (false, Some(envelope)) => envelope.first_words.clone(),
    };
    let time = design::aged("when", mail.kept.time, when);
    let who = div()
        .flex_none()
        .max_w_full()
        .truncate()
        .font_weight(design::weight::STRONG)
        .child(who);
    let line = div()
        .flex_1()
        .min_w_0()
        .flex()
        .map(|line| match ladder.touch {
            true => line.flex_col(),
            false => line.items_center().gap(design::space::SM),
        })
        .child(who)
        .child(quiet(caption, look).flex_1().min_w_0().truncate());
    let time = div()
        .flex_none()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(time);
    let folds = held.mails.len() > 1;
    let folder = entity.clone();
    let fold = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        folder.update(cx, |talk, cx| talk.unfold(id, cx));
    };
    let head = div()
        .id("head")
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.row)
        .when(folds, |head| {
            design::pressed(head, ladder)
                .role(Role::Button)
                .aria_expanded(is_unfolded)
                .focusable()
                .on_click(fold)
        })
        .child(face)
        .child(line)
        .child(time);
    let body = is_unfolded.then(|| {
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .pb(design::space::SM)
            .children(sender_note(talk, mail, look))
            .children(body(view, (entity, talk, held), mail, look, cx))
            .children(standing(view, talk, mail, look, cx))
    });
    let proof = (is_unfolded && envelope.is_some()).then(|| {
        let show = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.show_proof(id, cx);
        });
        icon_button(proof_id(id), "lock", ENCRYPTION_DETAILS, look, show)
    });
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(head.flex_1().min_w_0())
        .children(proof);
    div()
        .id(SharedString::from(format!("mail-{id}")))
        .role(Role::Article)
        .mx(design::space::BLOCK)
        .py(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(head)
        .children(body)
}

fn sender_note(talk: &Talk, mail: &Mail, look: &Look) -> Option<Div> {
    let envelope = talk.envelope(mail.id)?;
    let Look { ladder, theme, .. } = look;
    (envelope.sender == Sender::NotConfirmed).then(|| {
        let (ink, ground) = (theme.warning, theme.warning_soft);
        let badge = design::badge(
            "not-confirmed",
            say!(sender_not_confirmed),
            ladder,
            ink,
            ground,
        );
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(badge.self_start())
            .child(quiet(say!(this_address_may_not_be), look))
    })
}

fn body(
    view: &Email,
    (entity, talk, _): InThread,
    mail: &Mail,
    look: &Look,
    cx: Cx,
) -> Vec<AnyElement> {
    let id = mail.id;
    match talk.body(id) {
        None => vec![quiet(say!(this_device_cant_open_this_mail), look).into_any_element()],
        Some(Body::Reading(_)) => {
            let lines = coming("body-reading", look).inset().said(ROWS);
            vec![lines.build().into_any_element()]
        }
        Some(Body::Unread(refusal)) => {
            let again = entity.clone();
            let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                again.update(cx, |talk, cx| talk.read_body_again(id, cx));
            };
            let unread = refused("body", say!(this_mail_did_not_open), refusal, look, again).px_0();
            vec![unread.into_any_element()]
        }
        Some(Body::Read(opened)) => opened_body(view, (entity, talk), mail, opened, look, cx),
    }
}

pub(crate) fn copy_id(mail: MailId) -> SharedString {
    format!("copy-{mail}").into()
}

pub(crate) fn proof_id(mail: MailId) -> SharedString {
    format!("proof-{mail}").into()
}

/// Copies a mail's text whole on a phone, where a finger picks no words out of a page.
fn copy(view: &Email, mail: MailId, look: &Look, cx: Cx) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let answer = view.copied.of(&copy_id(mail), cx);
    let glyph = design::done_icon("copy", say!(copied), answer, ladder.icon, theme);
    let copy = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.copy_text(mail, cx);
    });
    let (id, named) = (copy_id(mail), say!(copy_text));
    design::icon_button(id, glyph, named, ladder, theme, copy).into_any_element()
}

/// What a mail says, its links opened where they are pressed and its pictures where they stand.
fn said(
    view: &Email,
    (mail, key): (MailId, &str),
    stretches: &[Stretch],
    look: &Look,
    cx: Cx,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let on_link = OnLink::new(|address: &String, _: &mut Window, cx: &mut App| {
        cx.host().open_link(address);
    });
    let plain = &mut markdown::as_code;
    let drawn = stretches.iter().enumerate().map(|(at, stretch)| {
        let key = format!("mail-{mail}-{key}-{at}");
        match stretch {
            Stretch::Said(blocks) => match ladder.touch {
                true => markdown::phone::markdown(&key, blocks, &on_link, plain, ladder, theme),
                false => markdown::desktop::render_blocks(&key, blocks, theme, &on_link, plain),
            },
            Stretch::Pictured {
                file,
                words,
                picture,
            } => pictured(view, (mail, *file), (key, words, picture), look, cx),
        }
    });
    drawn.collect()
}

/// A picture that stands in a mail, with a press that saves it where it is no mere sign.
fn pictured(
    view: &Email,
    (mail, file): (MailId, usize),
    (id, words, picture): (String, &str, &Picture),
    look: &Look,
    cx: Cx,
) -> AnyElement {
    if !holds_a_control(picture) {
        return picture_drawn(id, words, picture).into_any_element();
    }
    let save = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.save(mail, file, cx);
    });
    let named = match words.is_empty() {
        true => say!(save_picture).to_owned(),
        false => words::save_named(words),
    };
    let save = icon_button(format!("save-{file}"), "download", named, look, save);
    let save = save.enabled(view.out.is_none());
    picture_with((id, words, picture), save, look).into_any_element()
}

fn opened_body(
    view: &Email,
    (entity, talk): (&Entity<Talk>, &Talk),
    mail: &Mail,
    opened: &Opened,
    look: &Look,
    cx: Cx,
) -> Vec<AnyElement> {
    let (id, read) = (mail.id, &opened.read);
    let mut parts = Vec::new();
    let ours = view.at().map_or("", |at| at.address.as_str());
    let others = match mail.way {
        Way::In => addresses(&also_sent_to(read, ours)),
        Way::Out { .. } => Vec::new(),
    };
    if !others.is_empty() {
        let others = words::also_sent_to(&others.join(", "));
        parts.push(quiet(others, look).into_any_element());
    }
    if read.pictures_elsewhere > 0 {
        let left_out = words::pictures_left_out(read.pictures_elsewhere);
        parts.push(quiet(left_out, look).into_any_element());
    }
    if opened.own.is_empty() {
        parts.push(quiet(say!(this_mail_has_no_text), look).into_any_element());
    }
    parts.extend(said(view, (id, "own"), &opened.own, look, cx));
    let mut presses = Vec::new();
    if look.ladder.touch & !read.text.is_empty() {
        presses.push(copy(view, id, look, cx));
    }
    let is_shown = talk.shows_quoted(id);
    if !opened.quoted.is_empty() {
        let said = match is_shown {
            true => say!(hide_what_it_quotes),
            false => say!(show_what_it_quotes),
        };
        let shown = entity.clone();
        let show = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            shown.update(cx, |talk, cx| talk.show_quoted(id, cx));
        };
        let show = design::button("quoted", said, &look.ladder, &look.theme, show)
            .kind(design::Kind::Quiet)
            .small();
        presses.push(show.into_any_element());
    }
    if !presses.is_empty() {
        let row = div().flex().items_center().gap(design::space::XS);
        parts.push(row.children(presses).into_any_element());
    }
    if is_shown {
        parts.extend(said(view, (id, "quoted"), &opened.quoted, look, cx));
    }
    let files = read.files.iter().enumerate();
    let pictures = files.clone().filter_map(|(at, file)| {
        let picture = opened.pictures.get(&at)?;
        Some(picture_drawn(format!("picture-{at}"), &file.name, picture))
    });
    parts.extend(pictures.map(IntoElement::into_any_element));
    let chips = files.map(|(at, file)| {
        let save = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.save(id, at, cx);
        });
        let size = design::byte_size(file.bytes.len() as u64);
        let said = format!("{} · {size}", file.name);
        design::button(format!("file-{at}"), said, &look.ladder, &look.theme, save)
            .named(words::save_named(&file.name))
            .enabled(view.out.is_none())
    });
    let chips: Vec<_> = chips.collect();
    if !chips.is_empty() {
        let row = div().flex().flex_wrap().gap(design::space::XS);
        parts.push(row.children(chips).into_any_element());
    }
    parts
}

/// How far a letter of ours got, and what its writer can do about one that did not go out.
fn standing(view: &Email, talk: &Talk, mail: &Mail, look: &Look, cx: Cx) -> Option<Div> {
    let Way::Out {
        attempt, standing, ..
    } = &mail.way
    else {
        return None;
    };
    let Look { ladder, theme, .. } = look;
    let id = mail.id;
    let busy = view.out.is_some();
    let status = |said: String, tone: Tone| design::status("standing", said, tone, theme);
    let again = |cx: Cx| {
        let again = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.send_again(id, cx);
        });
        design::button("send-again", say!(send_again), ladder, theme, again)
            .kind(design::Kind::Outline)
            .busy(busy)
    };
    let column = div().flex().flex_col().gap(design::space::XS);
    Some(match standing {
        Standing::Sent { .. } => column.child(status(say!(sent).to_owned(), Tone::Good)),
        Standing::Waiting | Standing::Taken => {
            column.child(design::under_way("standing", say!(sending), theme))
        }
        Standing::NotTaken => column
            .child(status(say!(not_sent).to_owned(), Tone::Danger))
            .child(quiet(say!(mail_server_outside_could_not), look))
            .child(verb(look).child(again(cx))),
        Standing::Unknown => column
            .child(status(say!(we_cant_tell_if_this).to_owned(), Tone::Warning))
            .child(quiet(words::unknown_said(&twice(talk, mail)), look))
            .child(verb(look).child(again(cx))),
        Standing::Refused { why } => {
            let why = talk.why(mail, *attempt, why);
            let change = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
                view.write_over(id, cx);
            });
            let change = design::button("change", say!(change), ladder, theme, change)
                .kind(design::Kind::Outline)
                .enabled(talk.opened(id).is_some());
            column
                .child(status(say!(not_sent).to_owned(), Tone::Danger))
                .children(why.map(|why| quiet(why, look)))
                .child(verb(look).child(change))
        }
    })
}

/// Whom a letter sent twice reaches twice.
fn twice(talk: &Talk, mail: &Mail) -> String {
    outside(talk, mail).unwrap_or_else(|| say!(its_reader).to_owned())
}
