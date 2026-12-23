//! Settings shared across an account's devices go on where one part of them cannot: a folder whose
//! key no device holds is started again with what this device had, an item that does not open is
//! passed over and read once it does, and so is a request nobody here can answer.
use files::delivery::{Admission, Recipient, Request};
use files::{Query, Reply};
use view::methods::Query as Ask;

use super::*;

impl Laptop {
    fn follows(&mut self) {
        let seat = self.seat.clone();
        self.cx.update(&self.desk, |view, _, cx| {
            let fields = vec![settings::children("desk/", Kind::Text)];
            Shared::open(view, PROGRAM, fields, Some(seat), cx).unwrap();
        });
        self.cx.run_until_parked();
    }

    fn sets(&mut self, items: &[(&str, &str)]) {
        let items = items.iter().map(|(key, value)| {
            let value = settings::encode(&(*value).to_owned());
            ((*key).to_owned(), Some(value))
        });
        let items = items.collect();
        self.cx.update(&self.desk, |view, _, cx| {
            Shared::edit(view, settings::WriteMode::Edit, items, cx).unwrap();
        });
        self.cx.run_until_parked();
    }

    fn reads(&mut self, key: &str) -> Option<String> {
        (self.cx).update(&self.desk, |view, _, _| view.shared.value(key))
    }

    fn standing(&mut self) -> (bool, bool) {
        (self.cx).update(&self.desk, |view, _, _| {
            (view.held, view.shared.started_again())
        })
    }
}

fn folder(net: &Network) -> files::delivery::State {
    let asked = Query::ProgramPersonalOf {
        account: net.me(),
        program: PROGRAM.into(),
    };
    match net.query(files::PROGRAM, &asked) {
        Ok(Reply::PersonalFolder(Some(state))) => state,
        other => panic!("the settings folder: {other:?}"),
    }
}

fn some(value: &str) -> Option<String> {
    Some(value.to_owned())
}

#[test]
fn settings_whose_key_no_device_holds_start_again_with_what_this_device_had() {
    let net = network();
    let mut lost = Laptop::new(&net);
    lost.follows();
    lost.sets(&[("desk/reading", "The Overstory")]);
    assert_eq!(lost.standing(), (true, false));
    let first = folder(&net).personal.verifier;

    let mut laptop = Laptop::new(&net);
    laptop.cx.update(&laptop.desk, |view, _, cx| {
        let value = settings::encode(&"Mondays".to_owned());
        let items = vec![("desk/plan".to_owned(), Some(value))];
        let fields = vec![settings::children("desk/", Kind::Text)];
        Shared::open(view, PROGRAM, fields, None, cx).unwrap();
        Shared::edit(view, settings::WriteMode::Edit, items, cx).unwrap();
    });
    laptop.cx.run_until_parked();
    laptop.follows();
    assert_eq!(laptop.standing(), (true, true), "{:?}", laptop.lines());
    assert_ne!(folder(&net).personal.verifier, first);
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert_eq!(laptop.reads("desk/reading"), None);
    laptop.sets(&[("desk/reading", "Middlemarch")]);
    laptop.follows();
    assert_eq!(
        laptop.standing(),
        (true, true),
        "said until the person has read it"
    );
    laptop.cx.update(&laptop.desk, |view, _, cx| {
        Shared::heard_started_again(view, cx);
    });
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn settings_go_on_on_a_device_that_changed_its_signing_key() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays")]);
    let first = folder(&net).personal;
    laptop.seat.signer = net.move_key(net.me());
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false), "{:?}", laptop.lines());
    let now = folder(&net);
    assert_eq!(now.personal.epoch, first.epoch + 1, "its key was replaced");
    assert!(!now.rotation_needed);
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    laptop.sets(&[("desk/reading", "Middlemarch")]);
    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn a_setting_that_does_not_open_is_passed_over_and_read_once_it_does() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let broken = Rc::new(RefCell::new(None::<String>));
    let (chain, breaks) = (net.clone(), broken.clone());
    laptop.cx.host().handle::<Ask<files::Files>>(move |query| {
        let mut reply = chain.query(files::PROGRAM, &query)?;
        let entries = match &mut reply {
            Reply::PersonalUpdates(page) => &mut page.items,
            _ => return Ok(reply),
        };
        let mut breaks = breaks.borrow_mut();
        for row in entries {
            let path = breaks.get_or_insert_with(|| row.path.clone());
            let Some(entry) = row.entry.as_mut().filter(|_| *path == row.path) else {
                continue;
            };
            entry.meta.insert(files::sealed::WRAP.into(), "00".into());
        }
        Ok(reply)
    });
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays"), ("desk/reading", "Middlemarch")]);
    let read = [laptop.reads("desk/plan"), laptop.reads("desk/reading")];
    let missing = read.iter().filter(|value| value.is_none()).count();
    assert_eq!(missing, 1, "{read:?}");
    let path = broken.borrow().clone().expect("a row was broken");
    assert!(laptop.logged(&path), "{:?}", laptop.lines());
    laptop.sets(&[("desk/walk", "the river")]);
    assert_eq!(laptop.reads("desk/walk"), some("the river"));

    laptop.follows();
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert_eq!(laptop.reads("desk/reading"), some("Middlemarch"));
}

#[test]
fn a_request_nobody_here_can_answer_stops_nothing_else() {
    let net = network();
    let mut laptop = Laptop::new(&net);
    let (chain, account) = (net.clone(), net.me());
    laptop.cx.host().handle::<Ask<files::Files>>(move |query| {
        let mut reply = chain.query(files::PROGRAM, &query)?;
        let (Query::FolderRequests { path, epoch, .. }, Reply::FolderRequests(page)) =
            (&query, &mut reply)
        else {
            return Ok(reply);
        };
        page.items.push(Request {
            folder: path.clone(),
            epoch: *epoch,
            account,
            device: Admission {
                signer: vec![7; 32],
                generation: 0,
            },
            recipient: Recipient {
                kind: "ML-KEM-2048".into(),
                public_key: vec![1, 2, 3],
            },
        });
        Ok(reply)
    });
    laptop.follows();
    laptop.sets(&[("desk/plan", "Mondays")]);
    assert_eq!(laptop.standing(), (true, false));
    assert_eq!(laptop.reads("desk/plan"), some("Mondays"));
    assert!(laptop.logged("the request of 0707"), "{:?}", laptop.lines());
}
