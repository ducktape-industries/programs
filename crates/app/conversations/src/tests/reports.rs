//! A report reaches whoever operates the network with the words it is about, and only they read
//! and settle it; an operator deletes any message.
use ::program::implements::Called;
use ::program::{Env, MockHost, Origin, Program as _, code};
use identity_role::mock::{HostIdentity as _, Roster};
use notifications_trait::Report;
use notifier_trait::Reason;
use ownership_role::mock::Owns;

use super::{ADA, BO, CY, GENERAL, Talk, delete, post, room, roster, signer};
use crate::attributed::REPORT;
use crate::{Address, Op, PageRequest, Posting, Principal, Query, Reply, ReportRow, Resource};

fn cy_operates() -> Talk {
    let talk = Talk::with_room(Posting::Anyone);
    let people = Roster {
        keys: (1u64..=3).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    };
    talk.store.identity(people);
    let owns = Owns::network_of([3]);
    let answer = move |_: Env, asked: &[u8]| owns.answered(asked);
    let ownership = MockHost::role(abi::role::OWNERSHIP);
    let mut host = talk.store.borrow_mut();
    host.siblings.insert(ownership, Box::new(answer));
    drop(host);
    talk
}

fn told(talk: &Talk) -> Vec<Report> {
    talk.store
        .take_emissions()
        .into_iter()
        .filter_map(|message| Called::opened::<notifications_trait::Op, _>(&message.payload))
        .flat_map(notifications_trait::Op::reported)
        .filter(|report| report.object.kind() == REPORT)
        .collect()
}

fn reports(talk: &Talk, who: &Principal) -> Result<Vec<ReportRow>, String> {
    let reads = talk.store.query(talk.env(signer(who), None));
    let asked = Query::Reports {
        page: PageRequest::every(),
    };
    match crate::Conversations::query(&reads, asked) {
        Ok(Reply::Reports(page)) => Ok(page.items),
        Ok(other) => panic!("Reports answers reports: {other:?}"),
        Err(refusal) => Err(refusal.code),
    }
}

fn new_reports(talk: &Talk, who: &Principal) -> Result<u64, String> {
    let reads = talk.store.query(talk.env(signer(who), None));
    match crate::Conversations::query(&reads, Query::NewReports) {
        Ok(Reply::NewReports(new)) => Ok(new),
        Ok(other) => panic!("NewReports answers how many: {other:?}"),
        Err(refusal) => Err(refusal.code),
    }
}

fn report(resource: Resource, seq: Option<u64>, note: &str) -> Op {
    Op::Report {
        resource,
        seq,
        note: Some(note.into()),
    }
}

#[test]
fn a_report_tells_the_operators_and_keeps_the_words_through_their_delete() {
    let mut talk = cy_operates();
    talk.post(&ADA, "m1", "something vile", None);
    talk.ok(&BO, report(room(GENERAL), Some(1), "look"));
    let sent = told(&talk);
    assert_eq!(sent.len(), 1);
    let recipients: Vec<_> = (sent[0].relations.iter())
        .map(|noted| (noted.recipient, noted.reason.clone()))
        .collect();
    assert_eq!(recipients, [(3, Reason::Report)]);

    talk.ok(&CY, delete(1));
    assert!(talk.message(1).deleted);
    let held = reports(&talk, &CY).unwrap();
    assert_eq!(held[0].text.as_deref(), Some("something vile"));
    assert_eq!((held[0].by, held[0].author.clone()), (2, Some(ADA)));
    let unauthorized = Err(code::UNAUTHORIZED.to_owned());
    assert_eq!(reports(&talk, &ADA), unauthorized);
    assert_eq!(new_reports(&talk, &ADA), Err(code::UNAUTHORIZED.to_owned()));
    assert_eq!(new_reports(&talk, &CY), Ok(1));

    let settle = Op::SettleReport { number: 1 };
    assert_eq!(talk.refused(&BO, settle.clone()), code::UNAUTHORIZED);
    talk.store.take_emissions();
    talk.ok(&CY, settle.clone());
    let withdrawn = told(&talk);
    assert_eq!(withdrawn[0].object, sent[0].object);
    assert!(withdrawn[0].relations.is_empty());
    let settled = reports(&talk, &CY).unwrap()[0].settled.clone();
    assert_eq!(settled.map(|settled| settled.by), Some(3));
    assert_eq!(new_reports(&talk, &CY), Ok(0));
    talk.ok(&CY, settle);
    assert_eq!(new_reports(&talk, &CY), Ok(0), "settled once");
}

#[test]
fn an_account_is_reported_as_itself_and_each_report_is_named_by_its_number() {
    let mut talk = cy_operates();
    let ada = Resource::new("identity", "account", "1");
    talk.ok(&BO, report(ada.clone(), None, "spam"));
    talk.ok(&BO, report(ada.clone(), None, "again"));
    let held = reports(&talk, &CY).unwrap();
    let read: Vec<_> = (held.iter())
        .map(|report| (report.number, report.note.as_deref()))
        .collect();
    assert_eq!(read, [(2, Some("again")), (1, Some("spam"))]);
    assert_eq!(held[0].resource, ada);
    let named = Resource::new(crate::PROGRAM, REPORT, "2");
    let label = |who: &Principal, resource: &Resource| {
        let asked = Query::Label {
            resource: resource.clone(),
        };
        let reads = talk.store.query(talk.env(signer(who), None));
        match crate::Conversations::query(&reads, asked).unwrap() {
            Reply::Label(label) => label,
            other => panic!("Label answers a label: {other:?}"),
        }
    };
    let path = crate::link::path(&Address::of(named.clone()), None);
    assert_eq!(label(&CY, &named).map(|label| label.path), Some(path));
    assert_eq!(label(&BO, &named), None, "whoever runs the network alone");
    let absent = Resource::new(crate::PROGRAM, REPORT, "3");
    assert_eq!(label(&CY, &absent), None);
}

#[test]
fn only_a_direct_rooms_reader_reports_what_is_said_there() {
    let mut talk = cy_operates();
    let dm = talk.open_dm(1, 2);
    talk.ok(&ADA, post(&dm, "d1", "a threat", None));
    let by_an_outsider = report(room(&dm), Some(1), "what is this");
    assert_eq!(talk.refused(&CY, by_an_outsider), code::UNAUTHORIZED);
    talk.ok(&BO, report(room(&dm), Some(1), "help"));
    let reads = talk.store.query(talk.env(Origin::Root, None));
    let asked = Query::Reports {
        page: PageRequest::first(1),
    };
    let Ok(Reply::Reports(page)) = crate::Conversations::query(&reads, asked) else {
        panic!("the chain reads every report");
    };
    assert_eq!(page.items[0].text.as_deref(), Some("a threat"));
}
