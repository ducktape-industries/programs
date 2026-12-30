use pages::{Op, Style};
use view::methods::{BulkStep, Bulked, Call, Haptic, Held, HeldEnd, HostHaptic, OpBulk, OpHeld};

use super::left::{CHAIN, Chain, NOTES, PLANS, Send, at_plans, goes_to, paragraph, seated, types};
use super::*;

const SUB: PageId = 7;
const REASON: &str = "only its maker makes a page here";

impl Chain {
    fn carry_all(&self, steps: Vec<BulkStep>) -> Bulked {
        for step in steps {
            self.carry(15, op_of(&step));
        }
        Bulked::Applied {
            frame: FRAME,
            until: UNTIL,
            outputs: Vec::new(),
        }
    }

    fn takes_bulks(&self, host: &view::testing::FakeHost) {
        let chain = self.clone();
        host.handle::<OpBulk>(move |steps| Ok(chain.carry_all(steps)));
    }

    fn made(&self) -> bool {
        self.0.borrow().contains_key(&SUB)
    }

    fn linked(&self) -> bool {
        let pages = self.0.borrow();
        let mut marks = pages[&PLANS].blocks.iter().flat_map(|block| &block.marks);
        let url = link();
        marks.any(|mark| matches!(&mark.style, Style::Link(to) if *to == url))
    }
}

fn link() -> String {
    ducklink::mint(CHAIN, pages::PROGRAM, &[&SUB.to_string()]).expect("a page's link")
}

fn op_of(step: &BulkStep) -> Op {
    assert_eq!(step.target, pages::PROGRAM);
    borsh::from_slice(&step.body).expect("an op of pages")
}

fn picks_sub_page(cx: &mut TestAppContext) {
    cx.simulate_resize(1800., 1000.);
    for typed in ["/", "/sub-page"] {
        cx.simulate_input(&paragraph(), typed);
        cx.run_until_parked();
    }
    cx.simulate_field_key(&paragraph(), "enter");
    cx.run_until_parked();
}

#[test]
fn a_sub_page_and_its_link_are_one_write_and_it_opens_once_they_land() {
    let (mut cx, pages, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    picks_sub_page(&mut cx);
    let sent = cx.host().requests::<OpBulk>();
    assert_eq!(sent.len(), 1);
    let ops: Vec<Op> = sent[0].iter().map(op_of).collect();
    let [make, Op::Edit { page, .. }] = ops.as_slice() else {
        panic!("a page made and an edit, not {ops:?}");
    };
    let made = Op::CreatePage {
        page: SUB,
        place: Place::Shared,
        parent: Some(PLANS),
        title: String::new(),
    };
    assert_eq!((make, *page), (&made, PLANS));
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages), (None, Some(SUB)));
    let filed = cx.host().requests::<Submit<hierarchy_trait::Asked>>();
    assert!(filed.is_empty(), "the program files what it makes");
}

#[test]
fn a_refused_sub_page_leaves_neither_and_both_go_again_with_the_next_edit() {
    let (mut cx, pages, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().handle::<OpBulk>(|_| {
        Ok(Bulked::Refused {
            frame: FRAME,
            until: UNTIL,
            step: 0,
            refusal: view::host::Error::new("unauthorized", REASON),
        })
    });
    picks_sub_page(&mut cx);
    assert_eq!((chain.made(), chain.linked()), (false, false));
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    assert!(cx.has_text(REASON));
    chain.takes_bulks(&cx.host());
    types(&mut cx, "Plans");
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages).1, Some(SUB));
}

#[test]
fn letters_taken_back_leave_the_link_to_a_page_not_made_yet() {
    let (mut cx, pages, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().never::<OpBulk>();
    picks_sub_page(&mut cx);
    cx.simulate_focus(&paragraph());
    types(&mut cx, "Plans");
    cx.simulate_undo();
    cx.run_until_parked();
    assert_eq!(cx.field_text(&paragraph()).as_deref(), Some(""));
    let last = cx.update(&pages, |view, _, _| {
        let rows = &view.doc.as_ref().expect("the page is open").rows;
        rows.last()
            .expect("the link's row")
            .block
            .inline
            .text
            .clone()
    });
    assert_eq!(last, words::UNTITLED.said());
}

#[test]
fn a_network_that_runs_no_bulk_yet_makes_the_sub_page_then_links_it() {
    let (mut cx, pages, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().runs_no_bulk();
    picks_sub_page(&mut cx);
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages), (None, Some(SUB)));
}

fn refused(code: &str, why: &str) -> Submitted {
    Submitted::Refused {
        frame: FRAME,
        until: UNTIL,
        refusal: view::host::Error::new(code, why),
    }
}

#[test]
fn a_sub_page_made_there_before_its_link_was_refused_is_linked_by_the_next_edit() {
    let (mut cx, pages, chain) = at_plans();
    cx.host().runs_no_bulk();
    let made = chain.clone();
    cx.host().handle::<Send>(move |op| match op {
        Op::Edit { .. } => Ok(refused("unauthorized", REASON)),
        op => Ok(made.carry(15, op)),
    });
    picks_sub_page(&mut cx);
    assert_eq!((chain.made(), chain.linked()), (true, false));
    assert!(cx.has_text(REASON), "{:?}", cx.texts());
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Failed]);
    let held = chain.clone();
    cx.host().handle::<Send>(move |op| match op {
        Op::CreatePage { .. } => Ok(refused(abi::reason::ALREADY_EXISTS, "page 7 is taken")),
        op => Ok(held.carry(15, op)),
    });
    types(&mut cx, "Plans");
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages).1, Some(SUB));
}

#[test]
fn a_sub_page_that_was_made_already_is_linked_with_nothing_felt_to_fail() {
    let (mut cx, _, chain) = at_plans();
    cx.host().runs_no_bulk();
    let held = chain.clone();
    cx.host().handle::<Send>(move |op| {
        let is_make = matches!(op, Op::CreatePage { .. });
        let carried = held.carry(15, op);
        Ok(match is_make {
            true => refused(abi::reason::ALREADY_EXISTS, "page 7 is taken"),
            false => carried,
        })
    });
    picks_sub_page(&mut cx);
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert!(cx.host().requests::<HostHaptic>().is_empty());
}

#[test]
fn a_reader_who_left_before_the_answer_stays_where_they_went_and_the_page_is_linked() {
    let (mut cx, pages, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().never::<OpBulk>();
    picks_sub_page(&mut cx);
    goes_to(&mut cx, &pages, NOTES);
    chain.takes_bulks(&cx.host());
    cx.host().answer_held::<OpBulk>();
    cx.run_until_parked();
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages), (None, Some(NOTES)));
}

#[test]
fn a_link_taken_out_before_it_was_sent_makes_no_page() {
    let (mut cx, pages, chain) = at_plans();
    types(&mut cx, "Plans");
    picks_sub_page(&mut cx);
    let linked = cx.update(&pages, |view, _, _| {
        let rows = &view.doc.as_ref().expect("the page is open").rows;
        rows.last().expect("the link's row").id
    });
    let field = crate::hand::field_id(linked);
    assert_eq!(
        cx.field_text(&field).as_deref(),
        Some(words::UNTITLED.said())
    );
    cx.simulate_input(&field, "");
    cx.run_until_parked();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().answer_held::<Send>();
    cx.run_until_parked();
    assert_eq!((chain.made(), chain.linked()), (false, false));
    assert!(cx.host().requests::<OpBulk>().is_empty());
    assert_eq!(shown(&mut cx, &pages), (None, Some(PLANS)));
}

#[test]
fn a_redeploy_while_a_sub_page_is_made_makes_it_once_and_opens_it() {
    let (mut cx, _, chain) = at_plans();
    chain.takes_edits_of(&cx.host(), 15);
    cx.host().never::<OpBulk>();
    picks_sub_page(&mut cx);
    let host = cx.host();
    let saved = cx.snapshot().expect("the view is saved");
    let steps = host.requests::<OpBulk>().pop().expect("the write is out");
    let bulk = abi::bulk::Bulk {
        steps: (steps.iter())
            .map(|step| abi::bulk::Step {
                target: step.target.clone(),
                payload: step.body.clone(),
                fills: Vec::new(),
            })
            .collect(),
    };
    let call = Call {
        target: abi::bulk::PROGRAM.to_owned(),
        body: abi::encode(&bulk),
    };
    let (session, outbox) = (host.stream::<HostSession>(), host.stream::<OpHeld>());
    let pages = cx.restore::<Pages>(&saved).expect("the view is back");
    session.send(seated(15));
    cx.run_until_parked();
    outbox.send(Held::Now {
        holding: vec![call.clone()],
        ended: Vec::new(),
    });
    cx.run_until_parked();
    assert_eq!(host.requests::<OpBulk>().len(), 1, "it is not sent again");
    let carried = chain.carry_all(steps);
    outbox.send(Held::Ended(HeldEnd {
        call,
        answer: Ok(carried.submitted()),
    }));
    cx.run_until_parked();
    assert_eq!((chain.made(), chain.linked()), (true, true));
    assert_eq!(shown(&mut cx, &pages).1, Some(SUB));
}
