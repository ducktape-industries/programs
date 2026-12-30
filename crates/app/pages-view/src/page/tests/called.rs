//! An agent called in the page's own words: typed after an @, picked and written on after, then seen
//! at work right of that line until its turn is over.
use abi::open::Open;
use pages::Style;
use view::accounts::Accounts;
use view::methods::Query as Ask;
use view::wire::Node;

use super::two_writers::{ADA, Desk, Net, SHARED};
use super::*;

const PIM: u64 = 17;
const LINE: u64 = 5;

fn pim() -> identity::Face {
    identity::Face::from(identity::Profile {
        number: PIM,
        name: "pim".into(),
        kind: identity::Kind::User,
    })
}

fn calls_pim(net: &Net) -> bool {
    let line = net.tree().nodes()[&LINE].marks.clone();
    let mention = Style::Mention(format!("<@{PIM}>"));
    line.iter().any(|mark| mark.style == mention)
}

fn at_work() -> agents_trait::Mark {
    agents_trait::Mark {
        conversation: 170,
        agent: PIM,
        at: pages::discussed::block_address(SHARED, LINE),
        state: agents_trait::ActivityState::Preparing,
    }
}

/// Whoever runs the agents as they are once pim's turn starts with the words that call it, until `is_over`.
fn agents_answer(desk: &mut Desk, net: &Net, is_over: &Rc<Cell<bool>>) {
    let (net, is_over) = (net.clone(), is_over.clone());
    let host = desk.cx.host();
    host.handle::<Ask<agents_trait::Asked>>(move |query| match query {
        agents_trait::Query::Marks { .. } => {
            let works = calls_pim(&net) & !is_over.get();
            Ok(agents_trait::Reply::Marks(agents_trait::PageRows {
                items: works.then(at_work).iter().map(Open::of).collect(),
                next: None,
            }))
        }
        agents_trait::Query::Unanswered { .. } => Ok(agents_trait::Reply::Unanswered(Vec::new())),
        agents_trait::Query::Turns { .. } => Ok(agents_trait::Reply::Turns(Vec::new())),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    host.answer_held::<Ask<agents_trait::Asked>>();
    desk.cx.run_until_parked();
}

fn lands(desk: &mut Desk) {
    for _ in 0..3 {
        desk.sends();
        desk.hears();
    }
}

#[test]
fn an_agent_called_in_a_line_is_seen_at_work_right_of_it_until_its_turn_is_over() {
    let mark = format!(
        "pages-row-{LINE}-working-{}",
        working_view::mark_key(&at_work())
    );
    for (width, touch) in [(1600., false), (390., true)] {
        let net = Net::of(&["", "the next line"]);
        let is_over = Rc::new(Cell::new(false));
        let mut ada = Desk::of(&net, ADA);
        ada.cx.simulate_touch(touch);
        ada.cx.simulate_resize(width, 1000.);
        ada.cx.update(&ada.pages, |view, _, cx| {
            view.accounts = Accounts::holding([pim()]);
            cx.notify();
        });
        agents_answer(&mut ada, &net, &is_over);

        ada.types(LINE, "@");
        ada.types(LINE, "@pi");
        lands(&mut ada);
        assert!(!calls_pim(&net), "half a name calls nobody");
        assert!(ada.cx.find(&mark).is_none(), "{width}");

        ada.presses(LINE, "enter");
        ada.types(LINE, "@pim is the van booked?");
        lands(&mut ada);
        assert_eq!(net.words(), ["@pim is the van booked?", "the next line"]);
        assert!(calls_pim(&net), "{width}");
        let lane = ada.cx.node("pages-row-5-lane").children().iter();
        let beside: Vec<_> = lane.filter_map(Node::key).collect();
        assert!(beside.contains(&mark.as_str()), "{width}: {beside:?}");

        is_over.set(true);
        ada.hears();
        assert!(ada.cx.find(&mark).is_none(), "{width}: its turn is over");
    }
}
