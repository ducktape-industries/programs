//! Who reads an address: its people page, with the picker an owner of the network adds someone by,
//! the page such an owner finds every address on, and the one a new address is added on.
use email_contract::{Mailbox, MailboxId};
use identity_contract::Kind;
use view::accounts::{Found, Principal};
use view::design::{self, PickerList, placeholder};
use view::prelude::*;
use view::{Div, Stateful};

use crate::route::Route;
use crate::ui::{Cx, Look, coming, framed, icon_button, is_by_keys, quiet, refused, verb};
use crate::{Email, words};

const ADD: &str = "email-add-someone";
const TAKE_OFF: &str = "email-take-off";

/// The list open over the picker, and what is typed in its search.
#[derive(Default)]
pub(crate) struct Picking {
    over: Option<Bounds<Pixels>>,
    active: usize,
    search: TextField,
    scroll: UniformListScrollHandle,
}

impl Picking {
    fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

impl Email {
    pub(crate) fn look_for_whom(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.picking else {
            self.people.close();
            return;
        };
        let typed = open.typed();
        Found::look(
            self,
            &typed,
            cx,
            |view| &mut view.people,
            |view| &mut view.accounts,
        );
    }

    fn look_for_whom_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(design::picker_search(ADD));
        Found::show_more(self, cx, |view| &mut view.people, |view| &mut view.accounts);
    }

    fn toggle_whom(&mut self, cx: &mut Context<Self>) {
        self.picking = match self.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    fn close_whom(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    fn place_whom(&mut self, over: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        let Some(open) = unplaced else {
            return;
        };
        open.over = Some(over);
        window.focus(design::picker_search(ADD));
        cx.notify();
    }

    fn move_in_whom(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
        }
        cx.notify();
    }

    /// Whoever is picked reads every mail that came before, so an Enter picks the first one found
    /// only for a name typed and answered.
    fn enter_whom(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.picking else {
            return;
        };
        let (on, typed) = (open.active, open.typed());
        let is_answered = !typed.is_empty() && self.people.is_of(&typed);
        let is_meant = on > 0 || is_answered;
        let offered = self
            .managed()
            .map(|at| self.offered(at))
            .unwrap_or_default();
        let picked = offered.get(on).copied().filter(|_| is_meant);
        if let Some(account) = picked {
            self.pick_whom(account, cx);
        }
    }

    fn pick_whom(&mut self, account: u64, cx: &mut Context<Self>) {
        let Some(at) = self.managed() else {
            return;
        };
        let readers = at.readers.iter().copied().chain([account]).collect();
        let mailbox = at.id;
        self.close_whom(cx);
        self.set_readers(mailbox, readers, cx);
    }

    /// People of this network who don't read the address yet: only they have devices it can be
    /// sealed to.
    fn offered(&self, at: &Mailbox) -> Vec<u64> {
        let names = self.accounts.names();
        let is_a_person =
            |account: &u64| matches!(names.kind(&Principal::Account(*account)), Some(Kind::User));
        let found = self.people.faces().iter().map(|face| face.number);
        let others = found.filter(|account| !at.readers.contains(account));
        others.filter(is_a_person).collect()
    }

    fn asks_to_take_off(&mut self, account: Option<u64>, cx: &mut Context<Self>) {
        self.taking_off = account;
        cx.notify();
    }

    fn take_off(&mut self, mailbox: MailboxId, account: u64, cx: &mut Context<Self>) {
        let Some(at) = self.mailbox(mailbox) else {
            return;
        };
        let stay = at
            .readers
            .iter()
            .copied()
            .filter(|reader| *reader != account);
        self.set_readers(mailbox, stay.collect(), cx);
    }
}

/// Every address of the network, for an owner of it to say who reads which, or one of them open.
pub(crate) fn manage_pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    if view.managed().is_some() {
        return pane(view, look, cx);
    }
    let Look { ladder, theme, .. } = look;
    let head = (!look.alone)
        .then(|| design::heading("email-manage-title", say!(manage_addresses), 1, theme));
    let hint = match view.owns() {
        true => say!(every_address_of_this_network),
        false => say!(people_who_own_this_network),
    };
    let add = view.owns().then(|| {
        let add = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.go(Route::AddAddress, cx);
        });
        let add = design::button("email-add", say!(add_address), ladder, theme, add);
        verb(look).child(add.kind(design::Kind::Outline))
    });
    let mut page = div()
        .id("email-manage-page")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::BLOCK)
        .children(head)
        .child(quiet(hint, look));
    for mailbox in view.mailboxes() {
        page = page.child(address_row(view, mailbox, look, cx));
    }
    page.children(add).into_any_element()
}

fn address_row(view: &Email, mailbox: &Mailbox, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let id = mailbox.id;
    let open = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.go(Route::ManageOne(id), cx);
    });
    let readers: Vec<String> = mailbox.readers.iter().map(|it| view.named(*it)).collect();
    let row = design::row(SharedString::from(format!("address-{id}")), ladder, theme);
    let named = design::row_title(mailbox.address.clone(), ladder, theme);
    let read_by = design::row_caption(readers.join(", "), ladder, theme);
    design::pressed(row, ladder)
        .flex_none()
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .aria_label(mailbox.address.clone())
        .focusable()
        .on_click(open)
        .child(design::row_words(named).child(read_by))
        .child(design::chevron(ladder, theme))
}

pub(crate) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Some(at) = view.managed() else {
        return div().into_any_element();
    };
    let Look { ladder, theme, .. } = look;
    let head =
        (!look.alone).then(|| design::heading("email-people-of", at.address.clone(), 1, theme));
    let mut page = div()
        .id("email-people-page")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::BLOCK)
        .children(head)
        .child(quiet(say!(sealed_only_people_here_open), look))
        .child(
            design::section_head("email-readers", say!(who_reads_and_answers), ladder, theme)
                .px_0(),
        );
    for reader in &at.readers {
        page = page.child(reader_row(view, at, *reader, look, cx));
        if view.taking_off == Some(*reader) {
            page = page.child(take_off_ask(view, at, *reader, look, cx));
        }
    }
    let added = match view.owns() {
        true => div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(control(view, at, look, cx))
            .child(quiet(say!(they_will_read_everything_that), look)),
        false => quiet(say!(people_who_own_this_network_say), look),
    };
    page.child(added).into_any_element()
}

fn off_id(account: u64) -> SharedString {
    format!("email-reader-{account}-off").into()
}

fn reader_row(view: &Email, at: &Mailbox, reader: u64, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let who = view.named(reader);
    let may_go = view.owns() && at.readers.len() > 1;
    let cross = may_go.then(|| {
        let asks = cx.listener(move |view: &mut Email, pressed: &ClickEvent, window, cx| {
            view.asks_to_take_off(Some(reader), cx);
            if is_by_keys(pressed) {
                window.focus(TAKE_OFF);
            }
        });
        icon_button(off_id(reader), "x", words::take_off_named(&who), look, asks)
    });
    let is_last = view.owns() && at.readers.len() == 1;
    let note = is_last.then(|| design::row_caption(say!(someone_has_to_read_this), ladder, theme));
    let named = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().min_w_0().truncate().child(who.clone()))
        .children(note);
    div()
        .id(SharedString::from(format!("email-reader-{reader}")))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.row)
        .border_b_1()
        .border_color(theme.border)
        .child(design::face(
            view.accounts.faces().of(reader),
            ladder.avatar_inline,
            theme,
        ))
        .child(named)
        .children(cross)
}

fn take_off_ask(view: &Email, at: &Mailbox, reader: u64, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let (busy, mailbox) = (view.out.is_some(), at.id);
    let take = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.take_off(mailbox, reader, cx);
    });
    let take = design::button(TAKE_OFF, say!(take_off), ladder, theme, take)
        .kind(design::Kind::Primary)
        .busy(busy);
    let leave = cx.listener(move |view: &mut Email, pressed: &ClickEvent, window, cx| {
        view.asks_to_take_off(None, cx);
        if is_by_keys(pressed) {
            window.focus(off_id(reader));
        }
    });
    let leave = design::button("email-keep", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let who = view.named(reader);
    framed("email-take-off-ask", words::take_off_ask(&who), look)
        .child(quiet(say!(they_open_nothing_that_comes), look))
        .child(verb(look).child(take).child(leave))
}

fn control(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let toggled = cx.listener(|view: &mut Email, _: &(), _, cx| view.toggle_whom(cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let (named, said) = (say!(add_someone), say!(add_someone));
    let control =
        design::picker(ADD, named, said, ladder, theme, toggled).open(view.picking.is_some());
    let control = match view.out.is_some() {
        true => control.note(say!(adding)),
        false => control,
    };
    let list = list(view, at, look, cx);
    design::picker_with(control, list).children(anchor(view, cx))
}

fn anchor(view: &Email, cx: Cx) -> Option<impl IntoElement + use<>> {
    let open = view.picking.as_ref()?;
    let placed = cx.listener(|view: &mut Email, bounds: &Bounds<Pixels>, window, cx| {
        view.place_whom(*bounds, window, cx);
    });
    open.over.is_none().then(|| {
        sensor("email-add-someone-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    })
}

fn list(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Option<PickerList> {
    let open = view.picking.as_ref()?;
    let over = open.over?;
    let Look { ladder, theme, .. } = look;
    let moved = cx.processor(|view: &mut Email, index: usize, _, cx| view.move_in_whom(index, cx));
    let entered = cx.listener(|view: &mut Email, _: &(), _, cx| view.enter_whom(cx));
    let closed = cx.listener(|view: &mut Email, _: &(), _, cx| view.close_whom(cx));
    let again = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        view.look_for_whom_again(window, cx);
    });
    let (search, scroll) = (&open.search, &open.scroll);
    let mut list = design::picker_list(ADD, say!(add_someone), over, search, scroll, ladder, theme)
        .placeholder(say!(search_people))
        .active(open.active)
        .sought(view.people.is_of(&open.typed()), move |window, app| {
            entered(&(), window, app);
        })
        .refused(view.people.refused(), again)
        .on_move(moved)
        .on_dismiss(move |window, app| closed(&(), window, app));
    for account in view.offered(at) {
        let pick = cx.listener(move |view: &mut Email, _: &(), _, cx| view.pick_whom(account, cx));
        let id = SharedString::from(format!("{ADD}-{account}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        list = list.choice(design::picker_choice(id, view.named(account), pressed));
    }
    Some(list)
}

pub(crate) fn add_pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    if let Some(refusal) = view.domains.failed() {
        let again = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.read_domains(cx));
        let unread = refused(
            "email-domains",
            say!(connected_domains_did_not_read),
            refusal,
            look,
            again,
        );
        return unread.into_any_element();
    }
    let Some(domains) = view.domains.ready() else {
        let page = coming("email-domains-reading", look).said(placeholder::ROWS);
        return page.build().into_any_element();
    };
    let head =
        (!look.alone).then(|| design::heading("email-add-address", say!(add_address), 1, theme));
    let page = div()
        .id("email-add-page")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(head);
    let Some(domain) = domains.first() else {
        let card = framed("email-no-domain", say!(no_domain_is_connected_yet), look);
        return page
            .child(card.child(quiet(say!(ask_agent_here_to_connect), look)))
            .into_any_element();
    };
    let busy = view.out.is_some();
    let submit = cx.listener(|view: &mut Email, _: &(), _, cx| view.add_address(cx));
    let address = Input::new("email-new-address", &view.address, say!(address))
        .placeholder(words::address_on(domain))
        .disabled(busy)
        .on_submit(submit);
    let add = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.add_address(cx));
    let add = design::button("email-add-it", say!(add), ladder, theme, add)
        .kind(design::Kind::Primary)
        .enabled(!view.address.is_blank())
        .busy(busy);
    page.child(design::field(address, ladder, theme).label(say!(address)))
        .child(quiet(say!(you_read_it_first_add), look))
        .child(quiet(words::ending_hint(domain), look))
        .child(verb(look).child(add))
        .into_any_element()
}
