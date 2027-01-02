//! The calendar over a network that answers as it is told to: what a person does goes as the ops it
//! should, and what stands on the days shows.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use calendar_contract::{
    Answer, Contract, Does, Item, LinkAction, LinkOp, Moved, Op, Query, Reply, Shift, Shifted,
    Silent, Takes, When, Whole,
};
use identity_role::mock::found;
use identity_role::{Kind as Whose, Known, Profile, Query as Who, Reply as Told};
use view::host::Error;
use view::methods::{ChainHeads, Head, HostNavigate, HostRoute, HostSession, Navigation, Session};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, applied, refused};

use super::*;
use crate::held::Thing;

pub(crate) mod made;
mod menus;
mod month;
mod pasted;
mod phone;
mod private;
mod proposals;
mod screen;
mod zones;

const MINA: u64 = 15;
const JUN: u64 = 18;
/// Wednesday 3 February 2027, 11:42, on a clock that is at UTC.
const NOW: u64 = 1_801_654_920_000;

/// What the calendar of a small network holds, and what it answers about it.
#[derive(Clone, Default)]
struct Net {
    items: Vec<Thing>,
    lists: Vec<List>,
    /// What these days are missing, and of which list.
    silent: Vec<Silent>,
    whole: Option<Whole>,
    shifts: Vec<Shift>,
    /// What the link of a proposal offers its reader.
    offers: Vec<LinkAction>,
    /// What the programs make of an address, as it is now.
    takes: Rc<RefCell<Vec<Takes>>>,
}

fn who(asked: &Who) -> Told {
    let people = [(MINA, "Mina"), (JUN, "Jun")].map(|(number, name)| {
        Known::from(Profile {
            number,
            name: name.into(),
            kind: Whose::User,
        })
    });
    found(&people, asked).unwrap_or_else(|| panic!("the view asks identity {asked:?}"))
}

impl Net {
    fn of(items: Vec<Thing>) -> Net {
        Net {
            items,
            ..Net::default()
        }
    }

    fn answer(&self, asked: Query) -> Result<Reply, Error> {
        Ok(match asked {
            Query::Days { from, to, .. } => {
                let day = |text: &str| days::At::read(text).expect("a day").day;
                let (from, to) = (day(&from), day(&to));
                let here = self.items.iter().filter(|item| {
                    laid::touches(item).is_some_and(|(first, last)| (first <= to) & (last >= from))
                });
                let here = here.cloned().map(|thing| match thing {
                    Thing::Event(shown) => Item::Event(shown),
                    Thing::Listed(listed) => Item::Listed(listed),
                });
                let silent = self.silent.iter().cloned().map(Item::Silent);
                Reply::Days(calendar_contract::PageRows {
                    items: silent.chain(here).map(Open::from).collect(),
                    next: None,
                })
            }
            Query::Whole { event, .. } => {
                let whole = self
                    .whole
                    .clone()
                    .filter(|whole| whole.shown.event == event);
                Reply::Whole(whole.map(Open::from))
            }
            Query::Shifts { .. } => Reply::Shifts(Shifted {
                shifts: self.shifts.iter().cloned().map(Open::from).collect(),
                more: false,
            }),
            Query::Lists { .. } => Reply::Lists(calendar_contract::PageRows {
                items: self.lists.iter().cloned().map(Open::from).collect(),
                next: None,
            }),
            Query::Free { .. } => Reply::Free(calendar_contract::PageRows {
                items: Vec::new(),
                next: None,
            }),
            Query::Find { text, .. } => {
                let found = self.items.iter().filter_map(|item| match item {
                    Thing::Event(shown) => Some(shown),
                    Thing::Listed(_) => None,
                });
                let found = found.filter(|shown| shown.title.to_lowercase().contains(&text));
                Reply::Found(calendar_contract::PageRows {
                    items: found.cloned().map(Open::from).collect(),
                    next: None,
                })
            }
            Query::ClockOf { .. } => Reply::ClockOf(None),
            Query::LinkActions { .. } => Reply::LinkActions(self.offers.clone()),
            Query::Pasted { .. } => {
                let takes = self.takes.borrow();
                Reply::Pasted(takes.iter().cloned().map(Open::from).collect())
            }
            other => panic!("the view asks {other:?}"),
        })
    }
}

/// On a device in Britain.
fn handled(net: Net) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_locale(&["en-GB"]);
    let host = cx.host();
    host.handle::<Asked<Contract>>(move |asked| net.answer(asked));
    host.handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    host.handle::<Asked<identity_role::Contract>>(|asked| Ok(who(&asked)));
    // Which program a named link is of, asked once a list or a link is on screen.
    host.never::<Asked<programs_role::Contract>>();
    host.fills(MESSAGING, Some("talks"));
    cx
}

fn seat(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostSession>().send(Session {
        account: Some(MINA),
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
}

fn opened(net: Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    seat(&mut cx, route);
    cx
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

#[track_caller]
fn checked(cx: &TestAppContext, id: &str, on: bool) {
    assert_eq!(cx.interactivity(id).aria.toggled, Some(on.into()), "{id}");
}

fn types(cx: &mut TestAppContext, field: &str, words: &str) {
    cx.simulate_input(field, words);
    cx.run_until_parked();
}

/// Whether the keys are in this field.
fn has_the_keys(cx: &TestAppContext, field: &str) -> bool {
    cx.focused().and_then(view::wire::Node::key) == Some(field)
}

/// The pointer or a finger, pressed down, goes here.
fn goes_over(cx: &mut TestAppContext, on: &str, (x, y): (f32, f32)) {
    let moved = view::MouseMoveEvent {
        position: view::Point {
            x: view::px(x),
            y: view::px(y),
        },
        pressed_button: Some(view::MouseButton::Left),
        modifiers: view::Modifiers::default(),
    };
    cx.simulate_mouse_move(on, moved);
    cx.run_until_parked();
}

fn lets_go_at(cx: &mut TestAppContext, on: &str, (x, y): (f32, f32)) {
    let up = view::MouseUpEvent {
        button: view::MouseButton::Left,
        position: view::Point {
            x: view::px(x),
            y: view::px(y),
        },
        modifiers: view::Modifiers::default(),
        click_count: 1,
    };
    cx.simulate_mouse_up(on, up);
    cx.run_until_parked();
}

/// The menu of the event beside the days, once the screen has told where its button lies.
fn opens_its_menu(cx: &mut TestAppContext) {
    press(cx, "calendar-event-menu");
    cx.simulate_bounds("calendar-here-anchor", (1380., 60.), (28., 28.));
    cx.run_until_parked();
}

/// Presses the line of the menu that is open that says `label`.
#[track_caller]
fn picks(cx: &mut TestAppContext, label: &str) {
    let says_it = |id: &String| {
        let node = cx.find(id);
        node.is_some_and(|node| format!("{node:?}").contains(&format!("\"{label}\"")))
    };
    let line = (0..20)
        .map(|at| format!("calendar-menu-{at}"))
        .find(says_it);
    let line = line.unwrap_or_else(|| panic!("no {label:?} in {:?}", cx.texts()));
    press(cx, &line);
}

/// The month, on a screen where each week has room for two lines.
fn month_of(net: Net) -> TestAppContext {
    let mut cx = opened(net, "");
    press(&mut cx, "calendar-by-month");
    cx.simulate_bounds("calendar-month-ground", (0., 0.), (980., 480.));
    cx.run_until_parked();
    cx
}

/// Has the first that was sent and waits for its answer go through, and what is sent next wait.
fn goes_through(cx: &mut TestAppContext) {
    let mut is_first = true;
    cx.host().handle_or_hold::<Submit<Contract>>(move |_| {
        std::mem::take(&mut is_first).then(|| Ok(applied(Vec::new())))
    });
    cx.host().answer_held::<Submit<Contract>>();
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Contract>>()
}

#[track_caller]
fn is_at(cx: &TestAppContext, place: &str) {
    let steps = cx.host().requests::<HostNavigate>();
    let last = steps.last();
    assert!(
        matches!(last, Some(Navigation::Visit(at) | Navigation::Replace(at)) if at == place.as_bytes()),
        "{place} is not where {steps:?} leads"
    );
}

fn shows(cx: &TestAppContext, said: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(said))
}

#[track_caller]
fn says(cx: &TestAppContext, said: &str) {
    assert!(shows(cx, said), "{said:?} is not among {:?}", cx.texts());
}

#[track_caller]
fn says_no(cx: &TestAppContext, said: &str) {
    assert!(!shows(cx, said), "{said:?} is among {:?}", cx.texts());
}
