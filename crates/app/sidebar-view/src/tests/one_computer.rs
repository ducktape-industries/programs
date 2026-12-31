//! That one computer alone keeps the network, as its owners are told it: once, with the guide to a second
//! copy a press away, for a pointer and for a finger, until a second computer keeps one or the person puts
//! it away on any of their devices.
use std::cell::RefCell;

use files_sealed::settings::Values;
use ownership_role::mock::Owns;
use validators_role::mock::{Network, validator};
use validators_role::{Computer, Role};
use view::host::Error;
use view::methods::{HostSession, Session, WatchSlotWindows};
use view::testing::Standings;

use super::phone::tap;
use super::*;

const SAYS: &str = "This network lives on one computer";
const GUIDE: &str = "one-computer-guide";
const PUT_AWAY: &str = "one-computer-heard";
const KEPT: &str = "files-settings/values";

type Computers = Rc<RefCell<Vec<Computer>>>;

struct Seated {
    cx: TestAppContext,
    computers: Computers,
    members: Standings<validators_role::Contract>,
    touch: bool,
}

fn resident(key: u8) -> Computer {
    Computer {
        role: Some(Role::Resident),
        signs: false,
        ..validator(vec![key; 32])
    }
}

fn one_that_left(key: u8) -> Computer {
    Computer {
        role: None,
        ..validator(vec![key; 32])
    }
}

fn people_get_ducktape_from(cx: &TestAppContext, site: Option<&str>) {
    use profile_trait::{PUBLISHER, Query, Reply, Value};
    let site = site.map(|site| Value::Text(site.to_owned()));
    cx.host()
        .handle::<Asked<profile_trait::Asked>>(move |query| match query {
            Query::Entries { names } => {
                assert_eq!(names, [PUBLISHER]);
                Ok(Reply::Entries(vec![site.clone()]))
            }
            Query::Said { .. } => Err(Error::new(
                error::code::UNKNOWN_PROGRAM,
                "this network words nothing itself",
            )),
            other => panic!("the sidebar asked of the network's profile {other:?}"),
        });
}

impl Seated {
    fn on(mut cx: TestAppContext, owner: u64, computers: Vec<Computer>, touch: bool) -> Self {
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        shared(&cx, &Rc::new(Tree::default()));
        network_running(&cx, &[]);
        let owns = Owns::network_of([owner]);
        cx.host()
            .handle::<Asked<ownership_role::Contract>>(move |query| Ok(owns.answer(&query)));
        let computers: Computers = Rc::new(RefCell::new(computers));
        let answering = computers.clone();
        cx.host()
            .handle::<Asked<validators_role::Contract>>(move |query| {
                let network = Network {
                    computers: answering.borrow().clone(),
                    ..Network::of([])
                };
                network.answer(query)
            });
        people_get_ducktape_from(&cx, None);
        let members = cx.host().stand::<validators_role::Contract>();
        let session = cx.host().stream::<HostSession>();
        let slot_windows = cx.host().stream::<WatchSlotWindows>();
        cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            account: Some(READER),
            connected: true,
            ..Session::default()
        });
        slot_windows.send(filer_here());
        cx.run_until_parked();
        Self {
            cx,
            computers,
            members,
            touch,
        }
    }

    fn of_an_owner(computers: Vec<Computer>, touch: bool) -> Self {
        Self::on(TestAppContext::new(), READER, computers, touch)
    }

    fn presses(&mut self, key: &str) {
        match self.touch {
            true => tap(&mut self.cx, key),
            false => self.cx.simulate_click(key),
        }
        self.cx.run_until_parked();
    }

    fn joined_by(&mut self, computers: Vec<Computer>) {
        *self.computers.borrow_mut() = computers;
        self.members.moved();
        self.cx.run_until_parked();
    }

    fn is_told(&self) -> bool {
        self.cx.has_text(SAYS)
    }

    fn asked_which_computers(&self) -> usize {
        let asked = self.cx.host();
        asked.requests::<Asked<validators_role::Contract>>().len()
    }
}

#[test]
fn an_owner_reads_that_one_computer_keeps_the_network_and_a_press_leads_to_the_guide() {
    for touch in [true, false] {
        let mut owner = Seated::of_an_owner(vec![validator(vec![1; 32])], touch);
        assert!(owner.is_told(), "{:?}", owner.cx.texts());
        owner.presses(GUIDE);
        let visited = owner.cx.host().visited(LinkPlace::Here);
        assert_eq!(visited, ["https://ducktape.industries/docs/computers"]);
        assert!(owner.is_told(), "reading the guide makes no second copy");
        owner.cx.simulate_locale(&["ko-KR"]);
        owner.cx.run_until_parked();
        assert_eq!(owner.cx.left_in_english(&[]), [""; 0]);
    }
}

#[test]
fn the_guide_is_that_of_whoever_the_network_gets_ducktape_from() {
    let mut owner = Seated::of_an_owner(vec![validator(vec![1; 32])], false);
    people_get_ducktape_from(&owner.cx, Some("https://ducktape.example.org"));
    owner.cx.host().stand::<profile_trait::Asked>().moved();
    owner.cx.run_until_parked();
    owner.presses(GUIDE);
    let visited = owner.cx.host().visited(LinkPlace::Here);
    assert_eq!(visited, ["https://ducktape.example.org/docs/computers"]);
}

#[test]
fn one_put_away_stays_away_on_each_of_the_owners_devices() {
    for touch in [true, false] {
        let mut owner = Seated::of_an_owner(vec![validator(vec![1; 32])], touch);
        owner.presses(PUT_AWAY);
        assert!(!owner.is_told(), "{:?}", owner.cx.texts());
        let kept = owner.cx.host().kept::<Values>(KEPT);
        let other = TestAppContext::new();
        other.host().keep(KEPT, &kept.expect("shared settings"));
        let other = Seated::on(other, READER, vec![validator(vec![1; 32])], !touch);
        assert!(!other.is_told(), "{:?}", other.cx.texts());
        assert_eq!(other.asked_which_computers(), 0);
    }
}

#[test]
fn only_a_second_computer_that_keeps_a_copy_ends_it() {
    for touch in [true, false] {
        let one = validator(vec![1; 32]);
        let mut owner = Seated::of_an_owner(vec![one.clone(), one_that_left(2)], touch);
        assert!(owner.is_told(), "one that left keeps nothing");
        owner.joined_by(vec![one.clone(), resident(3)]);
        assert!(!owner.is_told(), "{:?}", owner.cx.texts());
        owner.joined_by(vec![one]);
        assert!(owner.is_told(), "the second one was taken out");
    }
}

#[test]
fn somebody_who_does_not_own_the_network_is_told_nothing_of_it() {
    let one = vec![validator(vec![1; 32])];
    let member = Seated::on(TestAppContext::new(), READER + 1, one, false);
    assert!(!member.is_told(), "{:?}", member.cx.texts());
    assert_eq!(member.asked_which_computers(), 0);
}
