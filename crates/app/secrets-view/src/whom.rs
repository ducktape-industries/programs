//! Who else may open a secret: the picker its owner finds people and agents in by name, and under it
//! each one let in, with a cross that asks before it takes them off. Every account a name finds can be
//! picked; an agent, which opens one only with a key of its own, and one with no device here say so.
use identity_contract::{Category, Kind};
use view::accounts::{Found, Principal};
use view::design::{Ladder, PickerList};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, TextField};

use crate::open::{LET_IN, Open, OpenSecret, Opener};
use crate::ui::{is_by_keys, verb};
use crate::{Secrets, words};

const TAKE_OFF: &str = "reader-take-off";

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

/// Why an account may have nothing here to open a value with.
#[derive(Clone, Copy)]
enum NoDevice {
    Agent,
    Afar,
}

impl NoDevice {
    fn found(self) -> &'static str {
        match self {
            NoDevice::Agent => say!(agent_with_a_key_of_its_own),
            NoDevice::Afar => say!(another_network_has_no_device),
        }
    }

    fn reads(self) -> &'static str {
        match self {
            NoDevice::Agent => say!(agent_opens_with_a_key_of_its_own),
            NoDevice::Afar => say!(from_another_network_it_has),
        }
    }
}

impl Secrets {
    fn toggle_whom(&mut self, cx: &mut Context<Self>) {
        if self.picking.is_some() {
            return self.close_whom(cx);
        }
        self.picking = Some(Picking::default());
        cx.notify();
    }

    fn place_whom(&mut self, over: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        let Some(open) = unplaced else {
            return;
        };
        open.over = Some(over);
        window.focus(design::picker_search(LET_IN));
        cx.notify();
    }

    fn move_in_whom(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
        }
        cx.notify();
    }

    /// Whoever is picked opens the value at once, which nothing calls back, so an Enter picks the first
    /// one found only for a text typed and answered, and never waits to pick somebody not yet shown.
    fn enter_whom(&mut self, cx: &mut Context<Self>) {
        let (Some(open), Open::Secret(secret)) = (&self.picking, &self.open) else {
            return;
        };
        let (on, typed) = (open.active, open.typed());
        if on == 0 && (typed.is_empty() || !self.people.is_of(&typed)) {
            return;
        }
        let secret = secret.clone();
        if let Some(account) = self.offered(&secret.get()).get(on).copied() {
            self.pick_whom(&secret, account, cx);
        }
    }

    fn close_whom(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    fn pick_whom(&mut self, open: &Entity<OpenSecret>, account: u64, cx: &mut Context<Self>) {
        if self.out.is_some() {
            return;
        }
        self.close_whom(cx);
        self.let_in(open, account, cx);
    }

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
        window.focus(design::picker_search(LET_IN));
        Found::show_more(self, cx, |view| &mut view.people, |view| &mut view.accounts);
    }

    fn offered(&self, open: &OpenSecret) -> Vec<u64> {
        let found = self.people.faces().iter().map(|face| face.number);
        let others = found.filter(|account| *account != open.owner);
        others.filter(|account| !open.picked(*account)).collect()
    }

    fn no_device(&self, account: u64) -> Option<NoDevice> {
        let names = self.accounts.names();
        match names.kind(&Principal::Account(account))? {
            Kind::Program {
                category: Category::Agent,
                ..
            } => Some(NoDevice::Agent),
            Kind::Foreign { .. } => Some(NoDevice::Afar),
            Kind::User | Kind::System(_) | Kind::Program { .. } => None,
        }
    }
}

fn anchor(view: &Secrets, cx: &mut Context<Secrets>) -> Option<impl IntoElement + use<>> {
    let open = view.picking.as_ref()?;
    let placed = cx.listener(|view: &mut Secrets, bounds: &Bounds<Pixels>, window, cx| {
        view.place_whom(*bounds, window, cx);
    });
    open.over.is_none().then(|| {
        let anchor = SharedString::from(format!("{LET_IN}-anchor"));
        sensor(anchor, div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    })
}

fn control(view: &Secrets, ladder: &Ladder, theme: &Theme, cx: &mut Context<Secrets>) -> Div {
    let toggled = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.toggle_whom(cx));
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let control = design::picker(
        LET_IN,
        say!(let_someone_open_it),
        say!(let_someone_open_it),
        ladder,
        theme,
        toggled,
    )
    .open(view.picking.is_some());
    let control = match view.out.is_some() {
        true => control.note(say!(working)),
        false => control,
    };
    let list = list(view, ladder, theme, cx);
    design::picker_with(control, list).children(anchor(view, cx))
}

fn list(
    view: &Secrets,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Option<PickerList> {
    let open = view.picking.as_ref()?;
    let Open::Secret(secret) = &view.open else {
        return None;
    };
    let over = open.over?;
    let moved =
        cx.processor(|view: &mut Secrets, index: usize, _, cx| view.move_in_whom(index, cx));
    let entered = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.enter_whom(cx));
    let closed = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.close_whom(cx));
    let again = cx.listener(|view: &mut Secrets, _: &ClickEvent, window, cx| {
        view.look_for_whom_again(window, cx);
    });
    let mut list = design::picker_list(
        LET_IN,
        say!(let_someone_open_it),
        over,
        &open.search,
        &open.scroll,
        ladder,
        theme,
    )
    .placeholder(say!(search_people_and_agents))
    .active(open.active)
    .sought(view.people.is_of(&open.typed()), move |window, app| {
        entered(&(), window, app);
    })
    .refused(view.people.refused(), again)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    for account in view.offered(&secret.get()) {
        let secret = secret.clone();
        let pick = cx.listener(move |view: &mut Secrets, _: &(), _, cx| {
            view.pick_whom(&secret, account, cx);
        });
        let id = SharedString::from(format!("{LET_IN}-{account}"));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let choice = design::picker_choice(id, view.named(account), pressed);
        list = list.choice(match view.no_device(account) {
            Some(why) => choice.caption(why.found()),
            None => choice,
        });
    }
    Some(list)
}

fn note(view: &Secrets, reader: Opener) -> Option<&'static str> {
    match reader {
        Opener::Account(account) => view.no_device(account).map(NoDevice::reads),
        Opener::Policy(_) => Some(say!(permission_you_made_earlier)),
    }
}

fn key(reader: Opener) -> String {
    match reader {
        Opener::Account(account) => format!("reader-{account}"),
        Opener::Policy(id) => format!("reader-policy-{id}"),
    }
}

fn row(
    view: &Secrets,
    secret: &Entity<OpenSecret>,
    (reader, who): (Opener, &str),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let key = key(reader);
    let (face, address) = match reader {
        Opener::Account(account) => (view.accounts.faces().of(account), None),
        Opener::Policy(id) => {
            let face = view::faces::Wearer::nobody(who.to_owned());
            (face, view.policy(id))
        }
    };
    let note = note(view, reader).map(|note| design::row_caption(note, ladder, theme));
    let named = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().min_w_0().truncate().child(who.to_owned()))
        .children(note);
    let policy = address.map(|address| {
        let id = SharedString::from(format!("{key}-open"));
        design::open_button(id, say!(see_who), address, ladder, theme).kind(design::Kind::Quiet)
    });
    let secret = secret.clone();
    let asks = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        secret.update(cx, |open, cx| open.asks_to_take_off(Some(reader), cx));
        if is_by_keys(pressed) {
            window.focus(TAKE_OFF);
        }
    });
    let cross = design::icon_button(
        SharedString::from(format!("{key}-off")),
        design::icon("x", ladder.icon),
        words::take_off_named(who),
        ladder,
        theme,
        asks,
    );
    div()
        .id(SharedString::from(key))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.row)
        .border_b_1()
        .border_color(theme.border)
        .child(design::face(face, ladder.avatar_inline, theme))
        .child(named)
        .children(policy)
        .child(cross)
}

fn question(
    view: &Secrets,
    secret: &Entity<OpenSecret>,
    (reader, who): (Opener, &str),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let asked = words::take_off_ask(who);
    let said = match reader {
        Opener::Account(_) => {
            let policy = view.policy_named(&secret.get());
            words::take_off_said(who, policy.as_deref())
        }
        Opener::Policy(_) => words::take_policy_off_said(who),
    };
    let busy = view.out.is_some();
    let taken = secret.clone();
    let take = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.take_off(taken.clone(), reader, is_by_keys(pressed), cx)
    });
    let left = secret.clone();
    let leave = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        left.update(cx, |open, cx| open.asks_to_take_off(None, cx));
        if is_by_keys(pressed) {
            window.focus(format!("{}-off", key(reader)));
        }
    });
    let take = design::button(TAKE_OFF, say!(take_off), ladder, theme, take)
        .kind(design::Kind::Primary)
        .busy(busy);
    let leave = design::button("reader-keep", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    div()
        .id("reader-off")
        .role(Role::Group)
        .aria_label(design::heard([asked.clone(), said.clone()]))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(asked))
        .child(said)
        .child(verb(ladder).gap(design::space::XS).child(take).child(leave))
}

pub(crate) fn readers(
    view: &Secrets,
    (secret, open): (&Entity<OpenSecret>, &OpenSecret),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let mut column =
        div().flex().flex_col().gap(design::space::XS).child(
            design::section_head("secret-readers", say!(who_can_open_it), ladder, theme).px_0(),
        );
    match (open.who_opens(), open.readers.failed()) {
        (Some(readers), _) if readers.is_empty() => {
            column = column.child(say!(only_you));
        }
        (Some(readers), _) => {
            for reader in readers {
                let who = view.reader_named(open, reader);
                let of = (reader, who.as_str());
                column = column.child(row(view, secret, of, ladder, theme, cx));
                if open.taking_off == Some(reader) {
                    column = column.child(question(view, secret, of, ladder, theme, cx));
                }
            }
        }
        (None, Some(refusal)) => {
            let retry = crate::ui::asks(secret, OpenSecret::read_readers);
            let why = words::unread(say!(who_can_open_it_did), &refusal.message);
            let refused = design::refused("readers", why, ladder, theme, retry);
            column = column.child(refused.px_0());
        }
        (None, None) => {
            let readers = design::coming("readers-read", say!(reading), ladder, theme).inset();
            let readers = readers.names(design::Lead::Face, design::placeholder::ROWS);
            column = column.child(readers.build());
        }
    }
    column
        .child(control(view, ladder, theme, cx))
        .child(design::quiet(say!(they_find_it_on_this), theme))
}
