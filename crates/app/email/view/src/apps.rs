//! The apps that mail people outside from an address: a row each in its details, and the page of one, which
//! shows every letter a person approved for it as it arrives, and lets whoever decides about the address take
//! all of it back.
use email_contract::{Approved, Mailbox, MailboxId, Op, Piece, Wording};
use view::design::{self, Inked, Inking, Paper, placeholder::Lead};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight};

use crate::address::{Asking, head, leave, part};
use crate::ui::{Cx, Look, coming, empty, framed, quiet, refused, verb};
use crate::{Email, send, words};

const STOP: &str = "email-app-stop";

/// An app that mails from an address, with the words a person approved for it.
#[derive(Clone, PartialEq)]
struct Sender {
    program: String,
    a_day: u32,
    sent_today: u32,
    words: Vec<Approved>,
}

async fn read(host: Host, mailbox: MailboxId) -> Result<Vec<Sender>, Error> {
    let apps = email_sealed::apps(&host, mailbox).await?.into_iter();
    let senders = apps.map(|app| Sender {
        program: app.program,
        a_day: app.a_day,
        sent_today: app.sent_today,
        words: app.words.into_iter().filter_map(|it| it.read()).collect(),
    });
    Ok(senders.collect())
}

/// What email keeps of the apps that mail from an address, for whoever has its details open.
pub(crate) struct Senders {
    mailbox: MailboxId,
    all: Reread<Vec<Sender>>,
}

impl Senders {
    fn of(mailbox: MailboxId, cx: &mut Context<Self>) -> Self {
        let all = Reread::default();
        let mut senders = Self { mailbox, all };
        senders.read(cx);
        senders
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let mailbox = self.mailbox;
        cx.reread(
            self,
            |senders| &mut senders.all,
            |_, reading| read(reading.host(), mailbox),
            Self::read,
        );
    }
}

impl Email {
    /// Holds which apps mail from the address whose details are open.
    pub(crate) fn open_senders(&mut self, cx: &mut Context<Self>) {
        let Some(mailbox) = self.detailed().map(|at| at.id) else {
            self.senders = None;
            return;
        };
        let held = self.senders.as_ref();
        let is_held = held.is_some_and(|senders| senders.get().mailbox == mailbox);
        if !is_held {
            self.senders = Some(cx.new(|cx| Senders::of(mailbox, cx)));
        }
    }

    pub(crate) fn app_called(&self, program: &str) -> String {
        let title = self.accounts.names().program_title(program);
        let last = || program.rsplit('/').next().unwrap_or(program);
        title.unwrap_or_else(last).to_owned()
    }

    fn turn(&mut self, called: String, cx: &mut Context<Self>) {
        if !self.turned.remove(&called) {
            self.turned.insert(called);
        }
        cx.notify();
    }

    fn stop_app(&mut self, cx: &mut Context<Self>) {
        let Some((at, program)) = self.detailed().zip(self.route.app()) else {
            return;
        };
        let op = Op::StopApp {
            address: at.address.clone(),
            program: program.to_owned(),
            words: None,
        };
        let sent = send::pressed(cx.host(), op);
        self.act(
            sent,
            |view, _, cx| {
                view.visits.replaces();
                view.leave_page(cx);
            },
            cx,
        );
    }
}

/// The apps that mail from an address, where any does.
pub(crate) fn listed(view: &Email, look: &Look, cx: Cx) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let entity = view.senders.as_ref()?;
    let senders = entity.get();
    let title = say!(apps_that_send_from_it);
    let part = part(look).child(design::section_head("email-apps", title, ladder, theme).px_0());
    if let Some(refusal) = senders.all.failed() {
        return Some(part.child(unread(entity, refusal, look)));
    }
    let all = senders.all.ready().filter(|all| !all.is_empty())?;
    let rows = all.iter().enumerate().map(|(which, sender)| {
        let is_last = which + 1 == all.len();
        row(view, sender, is_last, look, cx)
    });
    Some(part.children(rows.collect::<Vec<_>>()))
}

fn unread(entity: &Entity<Senders>, refusal: &Error, look: &Look) -> impl IntoElement + use<> {
    let entity = entity.clone();
    let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        entity.update(cx, |senders, cx| senders.read(cx));
    };
    let what = say!(these_apps_did_not_read);
    refused("email-apps-unread", what, refusal, look, again).px_0()
}

fn row(
    view: &Email,
    sender: &Sender,
    is_last: bool,
    look: &Look,
    cx: Cx,
) -> impl IntoElement + use<> {
    let Look { ladder, theme, .. } = look;
    let (program, called) = (sender.program.clone(), view.app_called(&sender.program));
    let id = SharedString::from(format!("email-app-{program}"));
    let face = design::face(
        Wearer::program(program.clone()),
        ladder.avatar_inline,
        theme,
    );
    let open = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        let route = view.route.of_app(program.clone());
        if let Some(route) = route {
            view.go(route, cx);
        }
    });
    let sends = words::app_sends(sender.words.len() as u32, sender.sent_today, sender.a_day);
    let title = design::row_title(called.clone(), ladder, theme);
    let said = design::row_words(title).child(design::row_caption(sends, ladder, theme));
    design::pressed(design::row(id, ladder, theme), ladder)
        .px_0()
        .flex_none()
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(called)
        .focusable()
        .on_click(open)
        .child(face)
        .child(said)
        .child(design::chevron(ladder, theme))
        .when(is_last, |row| row.border_b_0())
}

/// The page of the app that the route names.
pub(crate) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Some((at, program)) = view.detailed().zip(view.route.app()) else {
        return div().into_any_element();
    };
    let head = (!look.alone).then(|| head(view.app_called(program), look, cx));
    let page = div()
        .id("email-app")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(design::space::BLOCK)
        .pb(design::space::BLOCK);
    div()
        .size_full()
        .flex()
        .flex_col()
        .children(head)
        .child(page.child(held(view, at, program, look, cx)))
        .into_any_element()
}

fn held(view: &Email, at: &Mailbox, program: &str, look: &Look, cx: Cx) -> AnyElement {
    let Some(entity) = &view.senders else {
        return div().into_any_element();
    };
    let senders = entity.get();
    if let Some(refusal) = senders.all.failed() {
        return unread(entity, refusal, look).into_any_element();
    }
    let Some(all) = senders.all.ready() else {
        let rows = coming("email-app-reading", look).names(Lead::Face, 1);
        return rows.build().into_any_element();
    };
    let Some(sender) = all.iter().find(|sender| sender.program == program) else {
        let (title, hint) = (
            say!(it_sends_nothing_from_here),
            say!(nothing_stands_approved),
        );
        return empty("email-app-none", title, hint, look).into_any_element();
    };
    div()
        .flex()
        .flex_col()
        .child(how_much(at, sender, look))
        .child(letters(view, at, sender, look, cx))
        .children(view.decides().then(|| stopping(view, program, look, cx)))
        .into_any_element()
}

fn how_much(at: &Mailbox, sender: &Sender, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let share = sender.sent_today as f32 / sender.a_day.max(1) as f32;
    let (id, sent) = ("email-app-today", say!(sent_today));
    let reading = words::of_a_day(sender.sent_today, sender.a_day);
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .py(design::space::BLOCK)
        .child(quiet(sender.program.clone(), look))
        .child(quiet(words::sends_from(&at.address), look))
        .child(design::meter(id, sent, reading, share, ladder, theme))
}

/// Every letter it may send, the first one open: a press opens or closes one.
fn letters(view: &Email, at: &Mailbox, sender: &Sender, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let head = design::section_head("email-app-letters", say!(emails_it_may_send), ladder, theme);
    let each = sender.words.iter().enumerate().map(|(which, approved)| {
        let called = approved.words.name.clone();
        let is_open = (which == 0) != view.turned.contains(&called);
        let is_last = which + 1 == sender.words.len();
        letter(view, at, (which, is_open), approved, look, cx).when(!is_last, |letter| {
            letter.border_b_1().border_color(theme.border)
        })
    });
    part(look)
        .child(head.px_0())
        .children(each.collect::<Vec<_>>())
}

fn letter(
    view: &Email,
    at: &Mailbox,
    (which, is_open): (usize, bool),
    approved: &Approved,
    look: &Look,
    cx: Cx,
) -> Div {
    let Look { ladder, theme, .. } = look;
    let id = format!("email-app-letter-{which}");
    let called = approved.words.name.clone();
    let title = design::row_title(called.clone(), ladder, theme).font_weight(FontWeight::MEDIUM);
    let day = design::day_and_month(approved.at.time);
    let by = words::approved_by(&view.named(approved.by), &day);
    let said = design::row_words(title).child(design::row_caption(by, ladder, theme));
    let turns = {
        let called = called.clone();
        cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| view.turn(called.clone(), cx))
    };
    let row = design::row(SharedString::from(id.clone()), ladder, theme);
    let row = design::pressed(row, ladder)
        .px_0()
        .flex_none()
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(called)
        .aria_expanded(is_open)
        .focusable()
        .on_click(turns)
        .child(said)
        .child(design::fold_mark(is_open, ladder.icon_row).text_color(theme.faint))
        .border_b_0();
    let held = is_open.then(|| as_it_arrives(which, at, &approved.words, look));
    div()
        .child(row)
        .child(design::unfolded(format!("{id}-held"), held))
}

fn as_it_arrives(which: usize, at: &Mailbox, words: &Wording, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let said = |text: String| vec![Inked::new(text, Inking::Said)];
    let from = said(format!("{} <{}>", words.sender, at.address));
    let paper = Paper {
        heads: vec![
            (say!(from_whom).to_owned(), from),
            (say!(to).to_owned(), said(words.whom.clone())),
            (say!(subject).to_owned(), inked(words, &words.subject)),
        ],
        text: inked(words, &words.text),
    };
    let means = [(Inking::Example, say!(the_app_fills_these_in))];
    let legend = paper
        .has(Inking::Example)
        .then(|| design::paper_legend(means, ladder, theme));
    let id = SharedString::from(format!("email-app-paper-{which}"));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .pb(design::space::BLOCK)
        .child(design::paper(id, &paper, ladder, theme))
        .children(legend)
}

fn inked(words: &Wording, text: &str) -> Vec<Inked> {
    let pieces = words.in_examples(text).into_iter();
    let inked = pieces.map(|piece| match piece {
        Piece::Said(said) => Inked::new(said, Inking::Said),
        Piece::Blank(example) => Inked::new(example, Inking::Example),
    });
    inked.collect()
}

fn stopping(view: &Email, program: &str, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let what_follows = quiet(say!(it_stops_at_once), look);
    let part = part(look);
    if view.asking != Some(Asking::Stop) {
        let asks = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.asks(Some(Asking::Stop), cx);
        });
        let stop = design::button(STOP, say!(stop_its_emails), ladder, theme, asks);
        let stop = verb(look).child(stop.kind(design::Kind::Danger));
        return part.child(stop).child(what_follows);
    }
    let busy = view.out.is_some();
    let does = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.stop_app(cx));
    let does = design::button("email-app-stop-yes", say!(stop), ladder, theme, does)
        .kind(design::Kind::Danger)
        .busy(busy);
    let leave = leave("email-app-stop-no", STOP.into(), busy, look, cx);
    let about = words::stop_ask(&view.app_called(program));
    part.child(
        framed("email-app-stop-ask", about, look)
            .child(what_follows)
            .child(design::form_verbs(leave, does)),
    )
}
