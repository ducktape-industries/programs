//! A view of a program that knows nothing of calls, over an order of its own: what stands over the order
//! as people talk there, and what a press opens.
use abi::open::Open;
use calls_trait::{Asked as OfCalls, Query as AskedOf, Reply};
use identity_role::mock;
use view::accounts::Accounts;
use view::methods::{HostSession, Query, Session};
use view::testing::TestAppContext;

use super::*;
use crate::ui::Shown;

const CHAIN: &str = "testpond#0a1b2c3d";
const CALLS: &str = "acme/calls";
const ME: u64 = 7;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Order {
    #[serde(skip)]
    calls: Calls,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    session: Option<Session>,
    #[serde(skip)]
    is_shut: bool,
}

impl View for Order {
    const NAME: &'static str = "Orders";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Link,
        Capability::Blob,
        Capability::Chain,
    ];
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostSession>((), |view, session, cx| {
            view.session = session.ok();
            cx.notify();
        })
        .detach();
        cx.observe_self(|view, _, cx| {
            let shown: Vec<Address> = (!view.is_shut).then(order).into_iter().collect();
            settle(view, shown, cx);
        })
        .detach();
    }
}

impl Shows for Order {
    fn calls(&mut self) -> &mut Calls {
        &mut self.calls
    }

    fn reader(&self) -> Option<AccountNumber> {
        self.session.as_ref()?.account
    }

    fn chain(&self) -> &str {
        CHAIN
    }
}

impl Render for Order {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
        let shown = Shown {
            accounts: &self.accounts,
            ladder,
            theme: &theme,
        };
        let button = ui::button(&self.calls, &order(), ladder, &theme, cx);
        let line = ui::line(&self.calls, &order(), shown, cx);
        div().size_full().children(button).children(line)
    }
}

fn order() -> Address {
    Address::of(resource_trait::Resource::new(
        "garage/orders",
        "order",
        "12",
    ))
}

fn session(account: Option<AccountNumber>) -> Session {
    Session {
        chain_id: CHAIN.to_owned(),
        account,
        ..Session::default()
    }
}

/// The view over the order as `account` reads it, where a program keeps calls.
fn opened(account: Option<AccountNumber>) -> (TestAppContext, view::Entity<Order>) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.fills(calls_trait::NAME, Some(CALLS));
    host.handle::<Query<identity_role::Contract>>(|asked| {
        let name = |account| match account {
            2 => "Maya".to_owned(),
            3 => "Theo".to_owned(),
            account => format!("Guest {account}"),
        };
        Ok(mock::people(name, &asked).expect("who an account is"))
    });
    host.handle::<LinkVisit>(|_| Ok(()));
    talk(&cx, Some(&[]));
    let sessions = cx.host().stream::<HostSession>();
    let view = cx.open::<Order>();
    sessions.send(session(account));
    cx.run_until_parked();
    (cx, view)
}

/// Who talks at the order from now on; with none, no call can be held there.
fn talk(cx: &TestAppContext, joined: Option<&[AccountNumber]>) {
    let joined = joined.map(<[AccountNumber]>::to_vec);
    cx.host().handle::<Query<OfCalls>>(move |asked| {
        let AskedOf::At { places } = asked;
        let held = |at: Address| {
            assert_eq!(at, order());
            let joined = joined.clone()?;
            let path = vec!["at".to_owned(), "12".to_owned()];
            Some(Open::of(&Held { joined, path }))
        };
        Ok(Reply::At(places.into_iter().map(held).collect()))
    });
    cx.host().stand::<OfCalls>().moved();
}

fn button_says(cx: &TestAppContext) -> Option<String> {
    cx.find("call-here")?;
    let named = cx.interactivity("call-here").aria.label.as_deref();
    named.map(str::to_owned)
}

fn windows(cx: &TestAppContext) -> Vec<String> {
    cx.host().visited(LinkPlace::Window)
}

#[test]
fn a_call_starts_from_the_head_of_a_thing_in_a_window_of_its_own() {
    for touch in [false, true] {
        let (mut cx, _) = opened(Some(ME));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert_eq!(button_says(&cx).as_deref(), Some("Start a huddle"));
        assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
        cx.simulate_click("call-here");
        cx.run_until_parked();
        let way = ducklink::mint(CHAIN, CALLS, &["at", "12"]);
        assert_eq!(windows(&cx).last(), way.as_ref());
    }
}

#[test]
fn who_talks_at_a_thing_stands_over_it_and_whoever_opens_it_joins() {
    let (mut cx, _) = opened(Some(ME));
    talk(&cx, Some(&[2, 3]));
    cx.run_until_parked();
    let says = "Maya and Theo are in a huddle here";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert_eq!(button_says(&cx).as_deref(), Some("Join the huddle"));
    cx.simulate_click("call-enter");
    cx.run_until_parked();
    assert_eq!(windows(&cx).len(), 1);

    talk(&cx, Some(&[2]));
    cx.run_until_parked();
    assert!(cx.has_text("Maya is in a huddle here"), "{:?}", cx.texts());

    talk(&cx, Some(&[]));
    cx.run_until_parked();
    assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_reader_in_the_call_goes_back_into_it() {
    let (mut cx, _) = opened(Some(ME));
    talk(&cx, Some(&[2, ME]));
    cx.run_until_parked();
    let says = "You and Maya are in a huddle here";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert!(cx.has_text("Return"), "{:?}", cx.texts());
    assert_eq!(button_says(&cx).as_deref(), Some("Return to the huddle"));

    talk(&cx, Some(&[ME]));
    cx.run_until_parked();
    assert!(cx.has_text("You are in a huddle here"), "{:?}", cx.texts());
}

#[test]
fn a_phone_names_the_people_alone_and_says_the_rest_to_a_screen_reader() {
    let (mut cx, _) = opened(Some(ME));
    cx.simulate_touch(true);
    talk(&cx, Some(&[2]));
    cx.run_until_parked();
    assert!(cx.has_text("Maya"), "{:?}", cx.texts());
    talk(&cx, Some(&[2, 3]));
    cx.run_until_parked();
    assert!(cx.has_text("Maya and Theo"), "{:?}", cx.texts());
    let label = cx.interactivity("call-people").aria.label.as_deref();
    assert_eq!(label, Some("Maya and Theo are in a huddle here"));
}

#[test]
fn nothing_is_offered_where_no_call_can_be_held_or_nobody_can_come_in() {
    let shows_nothing = |cx: &TestAppContext| {
        assert!(cx.find("call-here").is_none(), "{:?}", cx.texts());
        assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
    };
    let (mut cx, view) = opened(Some(ME));
    talk(&cx, None);
    cx.run_until_parked();
    shows_nothing(&cx);

    talk(&cx, Some(&[2]));
    cx.run_until_parked();
    assert!(cx.find("call-line").is_some());
    cx.update(&view, |order, _, cx| {
        order.is_shut = true;
        cx.notify();
    });
    cx.run_until_parked();
    shows_nothing(&cx);

    let (mut cx, _) = opened(None);
    talk(&cx, Some(&[2]));
    cx.run_until_parked();
    shows_nothing(&cx);
}

#[test]
fn a_network_without_calls_is_asked_nothing_and_another_program_that_takes_them_over_is_followed() {
    let (mut cx, _) = opened(Some(ME));
    talk(&cx, Some(&[2]));
    cx.run_until_parked();
    cx.host().fills(calls_trait::NAME, None);
    cx.run_until_parked();
    let asked = cx.host().requests::<Query<OfCalls>>().len();
    assert!(cx.find("call-here").is_none(), "{:?}", cx.texts());
    assert!(cx.find("call-line").is_none(), "{:?}", cx.texts());
    talk(&cx, Some(&[3]));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Query<OfCalls>>().len(), asked);

    cx.host().fills(calls_trait::NAME, Some("garage/calls"));
    cx.run_until_parked();
    assert!(cx.has_text("Theo is in a huddle here"), "{:?}", cx.texts());
    cx.simulate_click("call-enter");
    cx.run_until_parked();
    let way = ducklink::mint(CHAIN, "garage/calls", &["at", "12"]);
    assert_eq!(windows(&cx).last(), way.as_ref());
}
