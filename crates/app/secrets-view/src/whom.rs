//! Who else may open a secret: the picker its owner finds people and agents in by name, and under it
//! each one let in, with a cross that asks before it takes them off. A person picked is let in at once.
//! Before an agent is, a card says who opens what the agent may.
use identity_contract::{Category, Kind};
use secrets_contract::{CopyState, ReaderStanding};
use view::accounts::{Found, Principal};
use view::design::{Ladder, PickerList};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, TextField};

use crate::open::{AgentPicked, LET_IN, OpenSecret};
use crate::ui::{framed, in_line, is_by_keys, verb};
use crate::{Secrets, words};

const TAKE_OFF: &str = "reader-take-off";
const LET_IT_IN: &str = "agent-let-in";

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

/// An account that is no person of this network.
#[derive(Clone, Copy)]
enum Other {
    Agent,
    Afar,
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

    /// A person picked opens the value at once, which nothing calls back, so an Enter picks the first
    /// one found only for a text typed and answered, and never waits to pick somebody not yet shown.
    fn enter_whom(&mut self, cx: &mut Context<Self>) {
        let (Some(open), Some(secret)) = (&self.picking, &self.open) else {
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
        self.picks(open, account, cx);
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
        others.filter(|account| !open.is_let_in(*account)).collect()
    }

    fn other(&self, account: u64) -> Option<Other> {
        let names = self.accounts.names();
        match names.kind(&Principal::Account(account))? {
            Kind::Program {
                category: Category::Agent,
                ..
            } => Some(Other::Agent),
            Kind::Foreign { .. } => Some(Other::Afar),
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
    let control = design::picker(LET_IN, say!(share), say!(share), ladder, theme, toggled)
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
    let secret = view.open.as_ref()?;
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
        say!(share),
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
        list = list.choice(match view.other(account) {
            Some(Other::Agent) => choice.caption(say!(agent)),
            Some(Other::Afar) => choice.caption(say!(from_another_network)),
            None => choice,
        });
    }
    Some(list)
}

fn note(view: &Secrets, reader: &ReaderStanding) -> Option<&'static str> {
    match (view.other(reader.account), reader.state) {
        (Some(Other::Afar), _) => Some(say!(from_another_network)),
        (_, CopyState::NoKey) => Some(say!(has_to_open_secrets_once)),
        (Some(Other::Agent), _) => Some(say!(agent_and_who_else)),
        (None, _) => None,
    }
}

fn key(account: u64) -> String {
    format!("reader-{account}")
}

fn row(
    view: &Secrets,
    secret: &Entity<OpenSecret>,
    (reader, who): (&ReaderStanding, &str),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let account = reader.account;
    let key = key(account);
    let face = view.accounts.faces().of(account);
    let note = note(view, reader).map(|note| design::row_caption(note, ladder, theme));
    let named = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().min_w_0().truncate().child(who.to_owned()))
        .children(note);
    let secret = secret.clone();
    let asks = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        secret.update(cx, |open, cx| open.asks_to_take_off(Some(account), cx));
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
        .child(cross)
}

/// A question in place: what a press does, said before it, with the way back.
struct Question {
    id: &'static str,
    asked: String,
    said: String,
}

impl Question {
    fn drawn(
        self,
        act: impl IntoElement,
        leave: impl IntoElement,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Stateful<Div> {
        let Question { id, asked, said } = self;
        framed(theme)
            .id(id)
            .role(Role::Group)
            .aria_label(design::heard([asked.clone(), said.clone()]))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(asked))
            .child(said)
            .child(verb(ladder).gap(design::space::XS).child(act).child(leave))
    }
}

fn taking_off(
    view: &Secrets,
    secret: &Entity<OpenSecret>,
    (account, who): (u64, &str),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let busy = view.out.is_some();
    let taken = secret.clone();
    let take = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.take_off(taken.clone(), account, is_by_keys(pressed), cx)
    });
    let left = secret.clone();
    let leave = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        left.update(cx, |open, cx| open.asks_to_take_off(None, cx));
        if is_by_keys(pressed) {
            window.focus(format!("{}-off", key(account)));
        }
    });
    let question = Question {
        id: "reader-off",
        asked: words::take_off_ask(who),
        said: words::take_off_said(who),
    };
    let take = design::button(TAKE_OFF, say!(remove_access), ladder, theme, take).busy(busy);
    let leave = design::button("reader-keep", say!(cancel), ladder, theme, leave).enabled(!busy);
    let (take, leave) = (
        take.kind(design::Kind::Primary),
        leave.kind(design::Kind::Quiet),
    );
    question.drawn(take, leave, ladder, theme)
}

fn letting_in(
    view: &Secrets,
    secret: &Entity<OpenSecret>,
    agent: &AgentPicked,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let (busy, account) = (view.out.is_some(), agent.account);
    let (who, manager) = (view.named(account), view.named(agent.manager));
    let manager = view.is_another(agent.manager).then_some(manager);
    let picked = secret.clone();
    let let_in = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.let_in(picked.clone(), account, is_by_keys(pressed), cx)
    });
    let left = secret.clone();
    let leave = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        left.update(cx, |open, cx| open.asks_to_let_in(None, cx));
        if is_by_keys(pressed) {
            window.focus(LET_IN);
        }
    });
    let question = Question {
        id: "agent-in",
        asked: words::let_in_ask(&who),
        said: words::let_in_said(agent, &who, manager.as_deref()),
    };
    let let_in = design::button(LET_IT_IN, say!(share), ladder, theme, let_in).busy(busy);
    let leave = design::button("agent-leave", say!(cancel), ladder, theme, leave).enabled(!busy);
    let (let_in, leave) = (
        let_in.kind(design::Kind::Primary),
        leave.kind(design::Kind::Quiet),
    );
    question.drawn(let_in, leave, ladder, theme)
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
            design::section_head("secret-readers", say!(who_has_access), ladder, theme).px_0(),
        );
    let stands = open.stands.ready().and_then(Option::as_ref);
    let let_in = |reader: &&ReaderStanding| reader.state != CopyState::TakenOff;
    let readers = stands.into_iter().flat_map(|stands| &stands.readers);
    let readers: Vec<&ReaderStanding> = readers.filter(let_in).collect();
    let is_shared = !readers.is_empty();
    match (stands, open.stands.failed()) {
        (Some(_), _) => {
            if !is_shared {
                column = column.child(say!(only_you));
            }
            for reader in readers {
                let who = view.named(reader.account);
                column = column.child(row(view, secret, (reader, &who), ladder, theme, cx));
                if open.taking_off == Some(reader.account) {
                    let of = (reader.account, who.as_str());
                    column = column.child(taking_off(view, secret, of, ladder, theme, cx));
                }
            }
        }
        (None, Some(refusal)) => {
            let retry = crate::ui::asks(secret, OpenSecret::read_stands);
            let why = words::unread(say!(could_not_load_who_has_access), &refusal.message);
            let refused = design::refused("readers", why, ladder, theme, retry);
            column = column.child(in_line(refused, ladder));
        }
        (None, None) => {
            let readers = design::coming("readers-read", say!(loading), ladder, theme).inset();
            let readers = readers.names(design::Lead::Face, design::placeholder::ROWS);
            column = column.child(readers.build());
        }
    }
    let picked = open.picked.as_ref();
    let picked = picked.map(|agent| letting_in(view, secret, agent, ladder, theme, cx));
    column
        .children(picked)
        .child(control(view, ladder, theme, cx))
        .children(is_shared.then(|| design::quiet(say!(they_find_it_in_secrets), theme)))
}
