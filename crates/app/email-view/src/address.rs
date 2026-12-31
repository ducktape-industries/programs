//! What there is to say about one address: who decides about it, who reads its mail, handing it on and
//! closing it. ownership says who decides, so what changes an address stands for them alone; one that
//! appeared under an ending has the ending's people, and can only be closed by itself.
use email_contract::{Mailbox, Op, PROGRAM, address_key, ending};
use ownership_role::act::Transfer;
use ownership_role::{Party, Writers};
use policy_view::item::standing;
use policy_view::{Item, Label, Standing};
use view::design::{self, placeholder::Lead};
use view::prelude::*;
use view::{Div, Stateful};

use crate::people::{For, control};
use crate::route::Route;
use crate::ui::{Cx, Look, Sees, coming, framed, icon_button, is_by_keys, quiet, refused};
use crate::{Email, apps, send, words};

const TAKE_OFF: &str = "email-take-off";
const HAND_OVER: &str = "email-hand-over";
const CLOSE: &str = "email-close";

/// What is asked once more before it is done, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asking {
    TakeOff(u64),
    /// Whom the address goes to, once one is picked.
    HandOver(Option<u64>),
    /// That an app mails no more from it.
    Stop,
    Close,
}

/// What ownership keeps of an address, for whoever has its details open.
pub(crate) struct Deciding {
    address: String,
    me: u64,
    standing: Reread<Standing>,
}

impl Deciding {
    fn of(address: String, me: u64, cx: &mut Context<Self>) -> Self {
        let standing = Reread::default();
        let mut deciding = Self {
            address,
            me,
            standing,
        };
        deciding.read(cx);
        deciding
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let item = Item {
            program: PROGRAM.to_owned(),
            key: address_key(&self.address),
            label: Label::Name(self.address.clone()),
        };
        let reader = Some(Party::Account(self.me));
        cx.reread(
            self,
            |deciding| &mut deciding.standing,
            |_, reading| standing(reading.host(), item, reader),
            Self::read,
        );
    }

    fn owner(&self) -> Option<&Party> {
        let owned = self.standing.ready()?.owned.as_ref()?;
        Some(&owned.owner)
    }

    /// Whom its policy lets decide too, beside the one who does.
    fn others(&self) -> Others<'_> {
        let standing = self.standing.ready();
        let owned = standing.and_then(|standing| standing.owned.as_ref());
        match owned.map(|owned| &owned.write) {
            None | Some(Writers::Owner) => Others::Named(Vec::new()),
            Some(Writers::Anyone) => Others::Anyone,
            Some(Writers::Listed(parties)) => {
                let beside = parties.iter().filter(|party| Some(*party) != self.owner());
                Others::Named(beside.collect())
            }
        }
    }
}

enum Others<'a> {
    Anyone,
    Named(Vec<&'a Party>),
}

/// The address whose people an address has: its own, or the ending it appeared under.
fn decided_of(at: &Mailbox) -> &str {
    let is_under_an_ending = at.home() != at.id;
    let ending = ending(&at.address).filter(|_| is_under_an_ending);
    ending.unwrap_or(&at.address)
}

impl Email {
    /// Holds what ownership keeps of the address whose details are open.
    pub(crate) fn open_details(&mut self, cx: &mut Context<Self>) {
        let address = self.detailed().map(|at| decided_of(at).to_owned());
        let (Some(me), Some(address)) = (self.account(), address) else {
            self.deciding = None;
            return;
        };
        let held = self.deciding.as_ref();
        let is_held = held.is_some_and(|deciding| deciding.get().address == address);
        if !is_held {
            self.deciding = Some(cx.new(|cx| Deciding::of(address, me, cx)));
        }
    }

    /// Whether the reader decides about the address whose details are open, which ownership says.
    pub(crate) fn decides(&self) -> bool {
        let Some(deciding) = &self.deciding else {
            return false;
        };
        let deciding = deciding.get();
        let standing = deciding.standing.ready();
        standing.is_some_and(|standing| standing.admits == Some(true))
    }

    /// The one person who decides about it, where that is a person.
    fn decider(&self) -> Option<u64> {
        match self.deciding.as_ref()?.get().owner()? {
            Party::Account(account) => Some(*account),
            Party::Program(_) | Party::Group(_) | Party::Vote => None,
        }
    }

    /// Whom it may be handed to: those who read it, so that whoever decides finds it among their own.
    pub(crate) fn may_have_it(&self, at: &Mailbox) -> Vec<u64> {
        let decider = self.decider();
        let readers = at.readers.iter().copied();
        readers.filter(|reader| Some(*reader) != decider).collect()
    }

    pub(crate) fn asks(&mut self, asking: Option<Asking>, cx: &mut Context<Self>) {
        (self.asking, self.picking) = (asking, None);
        cx.notify();
    }

    fn take_off(&mut self, account: u64, cx: &mut Context<Self>) {
        let Some(at) = self.detailed() else {
            return;
        };
        let readers = at.readers.iter().copied();
        let stay = readers.filter(|reader| *reader != account).collect();
        self.set_readers(at.id, stay, cx);
    }

    fn hand_over(&mut self, to: u64, cx: &mut Context<Self>) {
        let Some(key) = self.detailed().map(|at| address_key(decided_of(at))) else {
            return;
        };
        let handed = cx.host().act(Transfer {
            program: PROGRAM.to_owned(),
            key,
            to: Party::Account(to),
        });
        let sent = async move { send::output(handed.await) };
        self.act(sent, |view, _, _| view.asking = None, cx);
    }

    fn close_address(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.detailed() else {
            return;
        };
        let (mailbox, home) = (at.id, at.home());
        let leaves_to = match self.route {
            Route::ManageOne(_) => Route::Manage,
            _ if home != mailbox => Route::Inbox(home),
            _ => Route::All,
        };
        let sent = send::pressed(cx.host(), Op::Close { mailbox });
        self.act(
            sent,
            |view, _, cx| {
                view.visits.replaces();
                view.go(leaves_to, cx);
            },
            cx,
        );
    }
}

pub(crate) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Some(at) = view.detailed() else {
        return div().into_any_element();
    };
    let Look { ladder, theme, .. } = look;
    let head = (!look.alone).then(|| head(say!(address_details), look, cx));
    let (id, what) = ("email-details-address", say!(address));
    let address = design::value_to_copy(id, what, at.address.clone(), ladder, theme);
    let address = address.copies(&view.copied, |view: &mut Email| &mut view.copied, cx);
    let hand_over = match view.asking {
        Some(Asking::HandOver(to)) => Some(hand_over_ask(view, at, to, look, cx)),
        _ => None,
    };
    let parts = div()
        .id("email-details")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(design::space::BLOCK)
        .child(div().py(design::space::BLOCK).child(address))
        .child(who_decides(view, at, look, cx))
        .children(hand_over)
        .child(who_reads(view, at, look, cx))
        .children(apps::listed(view, look, cx))
        .children(view.decides().then(|| closing(view, at, look, cx)));
    div()
        .size_full()
        .flex()
        .flex_col()
        .children(head)
        .child(parts)
        .into_any_element()
}

/// The head of a page of an address's details, where a list stands beside it.
pub(crate) fn head(title: impl Into<SharedString>, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    const SEES: Sees = Sees {
        list: false,
        talk: false,
    };
    let back = cx
        .listener(|view: &mut Email, _: &ClickEvent, window, cx| view.step_back(SEES, window, cx));
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .min_h(ladder.header)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(design::back_arrow(
            "email-details-back",
            back,
            ladder,
            theme,
        ))
        .child(design::heading("email-details-title", title, 1, theme))
}

pub(crate) fn part(look: &Look) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .py(design::space::BLOCK)
        .border_t_1()
        .border_color(look.theme.border)
}

fn person_row(view: &Email, account: u64, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let face = view.accounts.faces().of(account);
    let face = design::face(face, ladder.avatar_inline, theme);
    party_row(face, view.named_here(account), look)
}

fn group_row(named: String, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let lead = design::icon("users", ladder.icon_row).text_color(theme.muted);
    party_row(lead, named, look)
}

fn party_row(lead: impl IntoElement, named: String, look: &Look) -> Div {
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(look.ladder.row)
        .child(lead)
        .child(div().flex_1().min_w_0().truncate().child(named))
}

fn who_decides(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let head = design::section_head("email-decides", say!(who_decides), ladder, theme).px_0();
    let part = part(look).child(head);
    let Some(entity) = &view.deciding else {
        return part;
    };
    let deciding = entity.get();
    if let Some(refusal) = deciding.standing.failed() {
        let again = entity.clone();
        let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            again.update(cx, |deciding, cx| deciding.read(cx));
        };
        let what = say!(who_decides_did_not_read);
        return part.child(refused("email-decides-unread", what, refusal, look, again).px_0());
    }
    let is_an_endings = at.home() != at.id;
    if is_an_endings && deciding.standing.ready().is_some() {
        return part.child(as_its_ending(at, look, cx));
    }
    let (Some(standing), Some(owner)) = (deciding.standing.ready(), deciding.owner()) else {
        let row = coming("email-decides-reading", look);
        return part.child(row.names(Lead::Face, 1).build());
    };
    let of = |party: &Party| match party {
        Party::Account(account) => person_row(view, *account, look),
        Party::Program(_) | Party::Group(_) | Party::Vote => {
            group_row(policy_view::party(party, &standing.names), look)
        }
    };
    let others = match deciding.others() {
        Others::Anyone => vec![group_row(say!(anyone_on_this_network).to_owned(), look)],
        Others::Named(parties) => parties.into_iter().map(of).collect(),
    };
    let what_they_do = (!others.is_empty()).then(|| quiet(say!(can_say_who_reads_too), look));
    let row = of(owner);
    let may_go_on = !view.may_have_it(at).is_empty();
    let is_asked = matches!(view.asking, Some(Asking::HandOver(_)));
    let hands_over = (standing.owns && may_go_on && !is_asked).then(|| {
        let asks = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.asks(Some(Asking::HandOver(None)), cx);
        });
        design::button(HAND_OVER, say!(hand_over_opens), ladder, theme, asks)
            .kind(design::Kind::Outline)
    });
    let nobody =
        (standing.owns && !may_go_on).then(|| quiet(say!(add_whoever_should_have_it), look));
    part.child(row.children(hands_over))
        .child(quiet(say!(says_who_reads_this_mail), look))
        .children(nobody)
        .children(others)
        .children(what_they_do)
}

fn as_its_ending(at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let home = at.home();
    let open = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.go(Route::People(home), cx);
    });
    let ending = decided_of(at).to_owned();
    let row = design::row("email-details-ending", ladder, theme);
    let row = design::pressed(row, ladder)
        .px_0()
        .role(Role::Button)
        .aria_label(ending.clone())
        .focusable()
        .on_click(open)
        .child(design::row_words(design::row_title(ending, ladder, theme)))
        .child(design::chevron(ladder, theme));
    div()
        .flex()
        .flex_col()
        .child(quiet(say!(it_came_with_its_first), look))
        .child(row)
}

fn hand_over_ask(view: &Email, at: &Mailbox, to: Option<u64>, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let busy = view.out.is_some();
    let named = to.map(|to| view.named(to));
    let does = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        if let Some(to) = to {
            view.hand_over(to, cx);
        }
    });
    let said = match &named {
        Some(who) => words::hand_over_to(who),
        None => say!(hand_over).to_owned(),
    };
    let does = design::button("email-hand-over-yes", said, ladder, theme, does)
        .kind(design::Kind::Primary)
        .enabled(to.is_some())
        .busy(busy);
    let leave = leave("email-hand-over-no", HAND_OVER.into(), busy, look, cx);
    let then = to.map(|to| match view.account() == Some(to) {
        true => say!(from_then_on_you_say).to_owned(),
        false => words::will_decide(&view.named(to)),
    });
    let then = then.map(|then| quiet(then, look));
    let head = design::section_head("email-new-owner-head", say!(new_owner), ladder, theme);
    part(look)
        .child(head.px_0())
        .child(control(view, at, For::Owner, look, cx))
        .children(then)
        .child(design::form_verbs(leave, does))
}

/// The button that leaves an ask undone, and puts the focus of the keys back where it was asked.
pub(crate) fn leave(
    id: &'static str,
    asked_at: SharedString,
    busy: bool,
    look: &Look,
    cx: Cx,
) -> design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<>> {
    let leave = cx.listener(move |view: &mut Email, pressed: &ClickEvent, window, cx| {
        view.asks(None, cx);
        if is_by_keys(pressed) {
            window.focus(asked_at.clone());
        }
    });
    design::button(id, say!(cancel), &look.ladder, &look.theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy)
}

fn who_reads(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let head = design::section_head("email-readers", say!(who_reads_mail), ladder, theme);
    let sealed = quiet(say!(sealed_only_people_here_open), look);
    let mut part = part(look).child(head.px_0()).child(sealed);
    let changes = view.decides() && at.home() == at.id;
    for reader in &at.readers {
        part = part.child(reader_row(view, at, *reader, changes, look, cx));
        if view.asking == Some(Asking::TakeOff(*reader)) {
            part = part.child(take_off_ask(view, *reader, look, cx));
        }
    }
    let add = changes.then(|| {
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(control(view, at, For::Reader, look, cx))
            .child(quiet(say!(they_will_read_everything_that), look))
    });
    part.children(add)
}

fn off_id(account: u64) -> SharedString {
    format!("email-reader-{account}-off").into()
}

/// A reader, with the way to take them off: not the last one, nor the one who decides, who hands the
/// address over first.
fn reader_row(
    view: &Email,
    at: &Mailbox,
    reader: u64,
    changes: bool,
    look: &Look,
    cx: Cx,
) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let is_last = at.readers.len() == 1;
    let may_go = changes && !is_last && view.decider() != Some(reader);
    let cross = may_go.then(|| {
        let asks = cx.listener(move |view: &mut Email, pressed: &ClickEvent, window, cx| {
            view.asks(Some(Asking::TakeOff(reader)), cx);
            if is_by_keys(pressed) {
                window.focus(TAKE_OFF);
            }
        });
        let named = words::take_off_named(&view.named(reader));
        icon_button(off_id(reader), "x", named, look, asks)
    });
    let note = (changes && is_last)
        .then(|| design::row_caption(say!(someone_has_to_read_this), ladder, theme));
    div()
        .id(SharedString::from(format!("email-reader-{reader}")))
        .flex()
        .flex_col()
        .child(person_row(view, reader, look).children(cross))
        .children(note)
}

fn take_off_ask(view: &Email, reader: u64, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let busy = view.out.is_some();
    let take = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.take_off(reader, cx);
    });
    let take = design::button(TAKE_OFF, say!(take_off), ladder, theme, take)
        .kind(design::Kind::Primary)
        .busy(busy);
    let leave = leave("email-keep", off_id(reader), busy, look, cx);
    let about = words::take_off_ask(&view.named(reader));
    framed("email-take-off-ask", about, look)
        .child(quiet(say!(they_open_nothing_that_comes), look))
        .child(design::form_verbs(leave, take))
}

fn closing(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    if view.asking != Some(Asking::Close) {
        let asks = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.asks(Some(Asking::Close), cx);
        });
        let row = design::sheet_row(CLOSE, say!(close_address), ladder, theme, asks);
        let row = row.icon("trash").danger();
        return part(look).child(row.about(say!(closing_deletes_its_mail_for)));
    }
    let is_ending = ending(&at.address) == Some(at.address.as_str());
    let what_goes = match (is_ending, at.home() == at.id) {
        (true, _) => say!(everyone_loses_all_mail_at_every),
        (false, true) => say!(everyone_loses_all_mail_and_it),
        (false, false) => say!(everyone_loses_all_mail_until),
    };
    let busy = view.out.is_some();
    let does = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.close_address(cx));
    let said = say!(close_and_delete_all_mail);
    let does = design::button("email-close-yes", said, ladder, theme, does)
        .kind(design::Kind::Danger)
        .busy(busy);
    let leave = leave("email-close-no", CLOSE.into(), busy, look, cx);
    let asked = framed("email-close-ask", words::close_ask(&at.address), look);
    part(look).child(
        asked
            .child(quiet(what_goes, look))
            .child(design::form_verbs(leave, does)),
    )
}
