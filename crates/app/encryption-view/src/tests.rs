//! Encryption on a fake host that answers for the program: what the page says of each thing and of whoever
//! opens one, and what a press does.
use std::cell::RefCell;
use std::rc::Rc;

use encryption_contract::{
    Contract, CopyState, Held, Opener, PROGRAM, PageRows, Public, Query, ROLE, Reply, Resource,
    SCHEME,
};
use resource_trait::{Address, Described, Label, What};
use rig::Network;
use view::methods::{HostSession, KeyState, Query as Asks, WatchKey};
use view::prelude::*;
use view::testing::{TestAppContext, sweep};

use crate::Encryption;

mod answers;
mod notifier;

const EMAIL: &str = "ducktape-industries/email";
const SUPPORT: &str = "support@example.org";
const NOTHING: &str = "Nothing encrypted yet";

type Said = Rc<RefCell<Result<Vec<Held>, Error>>>;

struct Page {
    cx: TestAppContext,
    net: Network,
    things: Said,
    mina: u64,
    jun: u64,
}

fn mailbox(id: &str) -> Resource {
    Resource::new(EMAIL, "mailbox", id)
}

fn held(id: &str, state: CopyState) -> Held {
    Held {
        thing: mailbox(id),
        bound_to: EMAIL.into(),
        version: 1,
        public: Public {
            scheme: SCHEME.to_owned(),
            key: Vec::new(),
        },
        copy: None,
        state,
    }
}

fn whole<T>(items: Vec<T>) -> PageRows<T> {
    PageRows { items, next: None }
}

fn row(of: &Resource) -> String {
    format!("encrypted-{}", of.key())
}

impl Page {
    fn of(things: Result<Vec<Held>, Error>) -> Page {
        let net = Network::new();
        let (me, mina, jun) = (net.me(), net.person("Mina Park"), net.person("Jun"));
        let things: Said = Rc::new(RefCell::new(things));
        let cx = TestAppContext::new();
        let host = cx.host();
        net.back(&host);
        host.fills(ROLE, Some(PROGRAM));
        let said = things.clone();
        host.handle::<Asks<Contract>>(move |query| match query {
            Query::Things { .. } => said.borrow().clone().map(|held| Reply::Things(whole(held))),
            Query::Openers { thing, .. } if thing == mailbox("3") => {
                let states = [
                    (me, CopyState::Opens),
                    (mina, CopyState::NoCopy),
                    (jun, CopyState::NoKey),
                ];
                let openers = states.map(|(account, state)| Opener { account, state });
                Ok(Reply::Openers(Some(whole(openers.to_vec()))))
            }
            other => panic!("unexpected query: {other:?}"),
        });
        host.handle::<Asks<resource_trait::Asked>>(|query| {
            let resource_trait::Query::Describe {
                what: What::Object { id, .. },
            } = query
            else {
                panic!("unexpected query: {query:?}")
            };
            let is_named = id == "3";
            let described = is_named.then(|| Described {
                at: Address::of(mailbox(&id)),
                seq: None,
                label: Some(Label {
                    title: SUPPORT.to_owned(),
                    path: vec![id],
                }),
            });
            Ok(resource_trait::Reply::Described(described))
        });
        Page {
            cx,
            net,
            things,
            mina,
            jun,
        }
    }

    fn opened(mut self, account: Option<u64>) -> Page {
        let host = self.cx.host();
        let session = host.stream::<HostSession>();
        let key = host.stream::<WatchKey>();
        self.cx.open::<Encryption>();
        session.send(Session {
            account,
            ..self.net.session()
        });
        key.send(KeyState::Open("0102".into()));
        self.cx.run_until_parked();
        self
    }

    fn seated(self) -> Page {
        let me = self.net.me();
        self.opened(Some(me))
    }

    fn clicks(&mut self, on: &str) {
        self.cx.simulate_click(on);
        self.cx.run_until_parked();
    }

    fn sees(&self, words: &str) {
        let texts = self.cx.texts();
        assert!(
            texts.iter().any(|text| text == words),
            "{words:?}: {texts:?}"
        );
    }

    fn has(&self, words: &str) -> bool {
        self.cx.texts().iter().any(|text| text == words)
    }
}

#[test]
fn each_thing_stands_by_the_name_its_program_gives_it_with_how_this_accounts_devices_stand() {
    let page = Page::of(Ok(vec![
        held("3", CopyState::Opens),
        held("4", CopyState::NoCopy),
        held("5", CopyState::Failed),
    ]))
    .seated();
    page.sees(SUPPORT);
    page.sees(say!(your_devices_can_open_it));
    page.sees("mailbox 4");
    page.sees(say!(your_devices_wait_for_its));
    page.sees("mailbox 5");
    page.sees(say!(your_devices_could_not_open));
}

#[test]
fn a_press_shows_who_opens_a_thing_and_what_each_waits_for_and_another_press_puts_it_away() {
    let mut page = Page::of(Ok(vec![held("3", CopyState::Opens)])).seated();
    assert!(!page.has("Mina Park"));
    page.clicks(&row(&mailbox("3")));
    page.sees("Mina Park");
    page.sees(say!(waits_for_its_key_from));
    page.sees("Jun");
    page.sees(say!(gets_key_after_opening_app));
    page.clicks(&row(&mailbox("3")));
    assert!(!page.has("Mina Park"));
    assert_ne!(page.mina, page.jun);
}

#[test]
fn an_account_that_opens_nothing_is_told_what_would_stand_here() {
    let page = Page::of(Ok(Vec::new())).seated();
    page.sees(NOTHING);
    page.sees(say!(what_you_can_open_and));
}

#[test]
fn a_list_that_did_not_read_says_why_and_reads_on_a_press() {
    let refused = Error::new("node_failed", "the node is away");
    let mut page = Page::of(Err(refused)).seated();
    let said = "What you can open did not read: the node is away";
    page.sees(said);
    *page.things.borrow_mut() = Ok(vec![held("3", CopyState::Opens)]);
    page.clicks("encrypted-retry");
    page.sees(SUPPORT);
    assert!(!page.has(said));
}

#[test]
fn whoever_has_no_account_is_led_to_one() {
    let page = Page::of(Ok(Vec::new())).opened(None);
    assert!(!page.has(NOTHING));
    page.sees("No account on this workspace");
}

#[test]
fn it_fits_a_phone_folded_and_unfolded() {
    let things = vec![held("3", CopyState::Opens), held("4", CopyState::NoCopy)];
    let mut page = Page::of(Ok(things)).seated();
    sweep(&mut page.cx, |cx| {
        for _ in 0..2 {
            cx.simulate_click(&row(&mailbox("3")));
            cx.run_until_parked();
        }
    });
}
