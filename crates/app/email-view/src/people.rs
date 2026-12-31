//! Whom an address is given to: the picker a reader is added and a new owner chosen by, the page an
//! owner of the network finds every address on, and the one a new address is added on.
use email_contract::Mailbox;
use identity_role::Kind;
use view::accounts::{Found, Principal};
use view::design::{self, PickerList, placeholder};
use view::prelude::*;
use view::{Div, Stateful};

use crate::address::{self, Asking};
use crate::route::Route;
use crate::ui::{Cx, Look, coming, framed, quiet, refused, verb};
use crate::{Email, apps, words};

/// What somebody is picked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum For {
    Reader,
    Owner,
}

impl For {
    fn id(self) -> &'static str {
        match self {
            For::Reader => "email-add-someone",
            For::Owner => "email-new-owner",
        }
    }

    fn said(self) -> &'static str {
        match self {
            For::Reader => say!(add_reader),
            For::Owner => say!(new_owner),
        }
    }
}

/// The list open over a picker, and what is typed in its search.
pub(crate) struct Picking {
    what: For,
    over: Option<Bounds<Pixels>>,
    active: usize,
    search: TextField,
    scroll: UniformListScrollHandle,
}

impl Picking {
    fn of(what: For) -> Self {
        Self {
            what,
            over: None,
            active: 0,
            search: TextField::default(),
            scroll: UniformListScrollHandle::default(),
        }
    }

    fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

impl Email {
    pub(crate) fn look_for_whom(&mut self, cx: &mut Context<Self>) {
        let open = self.picking.as_ref();
        let Some(open) = open.filter(|open| open.what == For::Reader) else {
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
        window.focus(design::picker_search(For::Reader.id()));
        Found::show_more(self, cx, |view| &mut view.people, |view| &mut view.accounts);
    }

    fn toggle_whom(&mut self, what: For, cx: &mut Context<Self>) {
        let is_open = self.picking.as_ref().is_some_and(|open| open.what == what);
        self.picking = (!is_open).then(|| Picking::of(what));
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
        window.focus(design::picker_search(open.what.id()));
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
        let at = self.detailed();
        let offered = at.map(|at| self.offered(at, For::Reader));
        let offered = offered.unwrap_or_default();
        let picked = offered.get(on).copied().filter(|_| is_meant);
        if let Some(account) = picked {
            self.pick_whom(account, For::Reader, cx);
        }
    }

    fn pick_whom(&mut self, account: u64, what: For, cx: &mut Context<Self>) {
        let Some(at) = self.detailed() else {
            return;
        };
        let readers = at.readers.iter().copied().chain([account]).collect();
        let mailbox = at.id;
        match what {
            For::Owner => self.asks(Some(Asking::HandOver(Some(account))), cx),
            For::Reader => {
                self.asks(None, cx);
                self.set_readers(mailbox, readers, cx);
            }
        }
    }

    fn offered(&self, at: &Mailbox, what: For) -> Vec<u64> {
        match what {
            For::Owner => self.may_have_it(at),
            For::Reader => self.may_read_it(at),
        }
    }

    /// People of this network who don't read the address yet: only they have devices it can be
    /// sealed to.
    fn may_read_it(&self, at: &Mailbox) -> Vec<u64> {
        let names = self.accounts.names();
        let is_a_person =
            |account: &u64| matches!(names.kind(&Principal::Account(*account)), Some(Kind::User));
        let found = self.people.faces().iter().map(|face| face.number);
        let others = found.filter(|account| !at.readers.contains(account));
        others.filter(is_a_person).collect()
    }
}

/// Every address of the network, for an owner of it to say who reads which, or one of them open.
pub(crate) fn manage_pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    if view.detailed().is_some() {
        return match view.route.app() {
            Some(_) => apps::pane(view, look, cx),
            None => address::pane(view, look, cx),
        };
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

pub(crate) fn control(view: &Email, at: &Mailbox, what: For, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let toggled = cx.listener(move |view: &mut Email, _: &(), _, cx| view.toggle_whom(what, cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let shown = match (what, view.asking) {
        (For::Reader, _) => what.said().to_owned(),
        (For::Owner, Some(Asking::HandOver(Some(to)))) => view.named_here(to),
        (For::Owner, _) => say!(pick_one_who_reads_it).to_owned(),
    };
    let open = view.picking.as_ref().filter(|open| open.what == what);
    let control = design::picker(what.id(), what.said(), shown, ladder, theme, toggled);
    let control = control.open(open.is_some());
    let is_adding = what == For::Reader && view.asking.is_none() && view.out.is_some();
    let control = match is_adding {
        true => control.note(say!(adding)),
        false => control,
    };
    let list = open.and_then(|open| list(view, at, open, look, cx));
    let anchor = open.and_then(|open| anchor(open, cx));
    design::picker_with(control, list).children(anchor)
}

fn anchor(open: &Picking, cx: Cx) -> Option<impl IntoElement + use<>> {
    let placed = cx.listener(|view: &mut Email, bounds: &Bounds<Pixels>, window, cx| {
        view.place_whom(*bounds, window, cx);
    });
    open.over.is_none().then(|| {
        sensor("email-picker-anchor", div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    })
}

fn list(view: &Email, at: &Mailbox, open: &Picking, look: &Look, cx: Cx) -> Option<PickerList> {
    let over = open.over?;
    let Look { ladder, theme, .. } = look;
    let moved = cx.processor(|view: &mut Email, index: usize, _, cx| view.move_in_whom(index, cx));
    let closed = cx.listener(|view: &mut Email, _: &(), _, cx| view.close_whom(cx));
    let (id, said) = (open.what.id(), open.what.said());
    let (search, scroll) = (&open.search, &open.scroll);
    let list = design::picker_list(id, said, over, search, scroll, ladder, theme)
        .placeholder(say!(search_people))
        .active(open.active)
        .on_move(moved)
        .on_dismiss(move |window, app| closed(&(), window, app));
    let mut list = match open.what {
        For::Owner => list,
        For::Reader => sought(view, open, list, cx),
    };
    let what = open.what;
    for account in view.offered(at, what) {
        let pick = cx.listener(move |view: &mut Email, _: &(), _, cx| {
            view.pick_whom(account, what, cx);
        });
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let row = SharedString::from(format!("{id}-{account}"));
        list = list.choice(design::picker_choice(
            row,
            view.named_here(account),
            pressed,
        ));
    }
    Some(list)
}

/// A reader is found among everybody here by the name typed, which the network answers.
fn sought(view: &Email, open: &Picking, list: PickerList, cx: Cx) -> PickerList {
    let entered = cx.listener(|view: &mut Email, _: &(), _, cx| view.enter_whom(cx));
    let again = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        view.look_for_whom_again(window, cx);
    });
    list.sought(view.people.is_of(&open.typed()), move |window, app| {
        entered(&(), window, app);
    })
    .refused(view.people.refused(), again)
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
