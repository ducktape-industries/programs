//! Who does a task, picked among the people and agents found by name: a picker on the new task's
//! page and one among the opened task's details, one list open at a time. Who was picked as it
//! opened leads it and picking them changes nothing, so its rows stay put as the task changes hands.
use identity_contract::{Category, Kind, Standing, name};
use view::accounts::{Found, Principal};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, TextField};

use crate::measures::OpenedLook;
use crate::steer::Change;
use crate::{Head, Tasks, facts};

const WHO: &str = "Who does it";
const NO_ONE: &str = "No one yet";

/// The task whose owner is picked: the one being made or the one opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    New,
    Opened,
}

impl Of {
    fn control(self) -> &'static str {
        match self {
            Of::New => "task-new-owner",
            Of::Opened => "task-give",
        }
    }
}

/// The list open over its control, and what is typed in its search.
pub(crate) struct Picking {
    of: Of,
    /// Who was picked as it opened: they lead it until it closes.
    opened_on: Option<u64>,
    over: Option<Bounds<Pixels>>,
    active: usize,
    search: TextField,
    /// The text entered: who it finds first is picked once that is known.
    entered: Option<String>,
    scroll: UniformListScrollHandle,
}

impl Picking {
    fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

impl Tasks {
    fn toggle_whom(&mut self, of: Of, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.picking.as_ref().is_some_and(|open| open.of == of);
        if is_open {
            return self.close_whom(window, cx);
        }
        self.picking = Some(Picking {
            of,
            opened_on: self.picked_now(of),
            over: None,
            active: 0,
            search: TextField::default(),
            entered: None,
            scroll: UniformListScrollHandle::default(),
        });
        cx.notify();
    }

    fn place_whom(&mut self, over: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let unplaced = self.picking.as_mut().filter(|open| open.over.is_none());
        let Some(open) = unplaced else {
            return;
        };
        open.over = Some(over);
        window.focus(design::picker_search(open.of.control()));
        cx.notify();
    }

    fn move_in_whom(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.picking {
            open.active = index;
        }
        cx.notify();
    }

    fn enter_whom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = &mut self.picking else {
            return;
        };
        let (of, on, typed) = (open.of, open.active, open.typed());
        let picks_who_is_found_first = on == 0 && !typed.is_empty();
        if picks_who_is_found_first && !self.people.is_of(&typed) {
            open.entered = self.people.is_out(&typed).then_some(typed);
            return cx.notify();
        }
        let offered = self.offered();
        let picked = offered.get(on.min(offered.len().saturating_sub(1)));
        if let Some(owner) = picked.copied() {
            self.pick_whom(of, owner, window, cx);
        }
    }

    fn close_whom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = self.picking.take() {
            window.focus(open.of.control());
        }
        cx.notify();
    }

    fn pick_whom(
        &mut self,
        of: Of,
        owner: Option<u64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_as_it_opened = (self.picking.as_ref()).is_some_and(|open| open.opened_on == owner);
        self.close_whom(window, cx);
        if is_as_it_opened {
            return;
        }
        match of {
            Of::New => self.give_the_new_one(owner, cx),
            Of::Opened => self.give(owner, cx),
        }
    }

    pub(crate) fn look_for_whom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let is_out = self.people.is_out(&typed);
        let entered = self.picking.as_mut().and_then(|open| {
            open.entered
                .take_if(|entered| !is_out | (*entered != typed))
        });
        if entered == Some(typed) {
            self.enter_whom(window, cx);
        }
    }

    fn look_for_whom_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(open) = &self.picking {
            window.focus(design::picker_search(open.of.control()));
        }
        Found::show_more(self, cx, |view| &mut view.people, |view| &mut view.accounts);
    }

    pub(crate) fn is_agent(&self, account: u64) -> bool {
        let names = self.accounts.names();
        matches!(
            names.kind(&Principal::Account(account)),
            Some(Kind::Program {
                category: Category::Agent,
                ..
            })
        )
    }

    /// Whether harness runs this agent, so a task given to it is begun with no word more.
    pub(crate) fn starts_by_itself(&self, account: u64) -> bool {
        let names = self.accounts.names();
        let Some(Kind::Program {
            category: Category::Agent,
            standing: Standing::Active,
            script: Some(script),
            ..
        }) = names.kind(&Principal::Account(account))
        else {
            return false;
        };
        script.calls == harness_contract::PROGRAM
    }

    fn picked_now(&self, of: Of) -> Option<u64> {
        match of {
            Of::New => self.new_ones_owner(),
            Of::Opened => self.open.head().and_then(|task| task.owner),
        }
    }

    /// Whom the open list offers: who led it as it opened, the reader and no one, where the text typed
    /// finds them as identity finds a name, and between them everyone identity found.
    fn offered(&self) -> Vec<Option<u64>> {
        let Some(open) = &self.picking else {
            return Vec::new();
        };
        let (picked, typed) = (open.opened_on, name::key(&open.typed()));
        let holds = |said: &str| name::has_a_word(&name::key(said), &typed);
        let is_found = |owner: &Option<u64>| {
            let said = owner.and_then(|owner| self.is_said_to_be(owner));
            holds(&self.called(*owner)) || said.is_some_and(holds)
        };
        let found = self.people.faces().iter().map(|face| face.number);
        let found = found.filter(|number| Some(*number) != self.account);
        let others = self.account.map(Some).into_iter().filter(is_found);
        let others = others.chain(found.map(Some));
        let no_one = picked.map(|_| None);
        std::iter::once(picked)
            .filter(is_found)
            .chain(others.filter(|other| *other != picked))
            .chain(no_one.into_iter().filter(is_found))
            .collect()
    }

    fn called(&self, owner: Option<u64>) -> String {
        match owner {
            Some(_) => self.who(owner),
            None => NO_ONE.to_owned(),
        }
    }

    fn is_said_to_be(&self, account: u64) -> Option<&'static str> {
        match self.account == Some(account) {
            true => Some("You"),
            false => self.is_agent(account).then_some("Agent"),
        }
    }
}

fn anchor(view: &Tasks, of: Of, cx: &mut Context<Tasks>) -> Option<impl IntoElement + use<>> {
    let open = view.picking.as_ref().filter(|open| open.of == of);
    let placed = cx.listener(|view: &mut Tasks, bounds: &Bounds<Pixels>, window, cx| {
        view.place_whom(*bounds, window, cx);
    });
    open.is_some_and(|open| open.over.is_none()).then(|| {
        let anchor = SharedString::from(format!("{}-anchor", of.control()));
        sensor(anchor, div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(placed)
    })
}

pub(crate) fn control(
    view: &Tasks,
    owner: Option<u64>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let is_open = view.picking.as_ref().is_some_and(|open| open.of == Of::New);
    let toggled = cx.listener(|view: &mut Tasks, _: &(), window, cx| {
        view.toggle_whom(Of::New, window, cx);
    });
    let toggled = move |window: &mut Window, app: &mut App| toggled(&(), window, app);
    let called = view.called(owner);
    let control = design::picker(Of::New.control(), WHO, called, ladder, theme, toggled);
    let held = div()
        .relative()
        .child(control.open(is_open))
        .children(anchor(view, Of::New, cx));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(crate::ui::caption(WHO, ladder, theme))
        .child(held)
}

pub(crate) fn row(
    view: &Tasks,
    task: &Head,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let OpenedLook { ladder, theme, .. } = look;
    let line = facts::fact("Done by", look);
    let line = match task.owner {
        Some(owner) => line.child(facts::who(view, owner, look)),
        None => line.child(div().flex_1().child(NO_ONE)),
    };
    if view.account().is_none() {
        return line.into_any_element();
    }
    let line = line
        .id(Of::Opened.control())
        .role(Role::ComboBox)
        .aria_label(WHO)
        .focusable();
    if let Some(change) = view.changing(task.id) {
        let line = line.aria_expanded(false).aria_disabled(true);
        return match change {
            Change::Owner => line
                .aria_busy(true)
                .child(design::spinner("busy", WHO, theme)),
            Change::Status(_) => line.child(design::chevron(ladder, theme)),
        }
        .into_any_element();
    }
    let is_open = (view.picking.as_ref()).is_some_and(|open| open.of == Of::Opened);
    let toggled = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.toggle_whom(Of::Opened, window, cx);
    });
    let line = line
        .relative()
        .cursor_pointer()
        .child(design::chevron(ladder, theme))
        .children(anchor(view, Of::Opened, cx));
    design::pressed(line, ladder)
        .aria_expanded(is_open)
        .on_click(toggled)
        .into_any_element()
}

pub(crate) fn list(
    view: &Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<AnyElement> {
    let open = view.picking.as_ref()?;
    let (of, over) = (open.of, open.over?);
    let moved = cx.processor(|view: &mut Tasks, index: usize, _, cx| view.move_in_whom(index, cx));
    let entered = cx.listener(|view: &mut Tasks, _: &(), window, cx| view.enter_whom(window, cx));
    let closed = cx.listener(|view: &mut Tasks, _: &(), window, cx| view.close_whom(window, cx));
    let again = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.look_for_whom_again(window, cx);
    });
    let mut list = design::picker_list(
        of.control(),
        WHO,
        over,
        &open.search,
        &open.scroll,
        ladder,
        theme,
    )
    .placeholder("Search people and agents")
    .active(open.active)
    .sought(view.people.is_of(&open.typed()), move |window, app| {
        entered(&(), window, app);
    })
    .refused(view.people.refused(), again)
    .on_move(moved)
    .on_dismiss(move |window, app| closed(&(), window, app));
    let picked = view.picked_now(of);
    for owner in view.offered() {
        let pick = cx.listener(move |view: &mut Tasks, _: &(), window, cx| {
            view.pick_whom(of, owner, window, cx);
        });
        let named = owner.map_or_else(|| "no-one".to_owned(), |owner| owner.to_string());
        let id = SharedString::from(format!("{}-{named}", of.control()));
        let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
        let choice = design::picker_choice(id, view.called(owner), pressed).picked(owner == picked);
        list = list.choice(match owner.and_then(|owner| view.is_said_to_be(owner)) {
            Some(said) => choice.caption(said),
            None => choice,
        });
    }
    Some(list.into_any_element())
}
